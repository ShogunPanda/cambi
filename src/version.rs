use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use anyhow::{Context, Result, anyhow};
use git2::{Repository, Signature, Status, StatusOptions};
use regex::Regex;
use semver::Version;

use crate::{
  changelog::execute_changelog_command,
  cli::{ChangelogArgs, CommitArgs, SemverArgs, UpdateArgs, VersionArgs},
  config::EffectiveConfig,
  conventional::{BumpLevel, infer_bump},
  filters::CommitFilter,
  git::{read_commits, read_tags},
};

fn bump_semver(current: Version, bump: BumpLevel) -> Version {
  let mut next = current;

  match bump {
    BumpLevel::Major => {
      next.major += 1;
      next.minor = 0;
      next.patch = 0;
    }
    BumpLevel::Minor => {
      next.minor += 1;
      next.patch = 0;
    }
    BumpLevel::Patch => {
      next.patch += 1;
    }
  }

  next
}

pub fn normalize_semver(raw: &str) -> Result<Version> {
  let normalized = raw.trim().trim_start_matches('v').to_string();
  Version::parse(&normalized).context(format!("Invalid semver '{}'", raw.trim()))
}

pub fn latest_tag_version(tag_pattern: &str) -> Result<Version> {
  let tags = read_tags(tag_pattern)?;

  for tag in tags {
    if let Ok(version) = normalize_semver(&tag.name) {
      return Ok(version);
    }
  }

  Ok(Version::new(0, 0, 0))
}

#[derive(Debug, Clone)]
pub enum UpdateTarget {
  Bump(BumpLevel),
  Exact(Version),
}

fn resolve_target_version(current: Version, target: &UpdateTarget) -> Version {
  match target {
    UpdateTarget::Bump(bump) => bump_semver(current, *bump),
    UpdateTarget::Exact(version) => version.clone(),
  }
}

fn parse_update_target(target: Option<&str>, commits_bump: BumpLevel) -> Result<UpdateTarget> {
  let Some(raw_target) = target else {
    return Ok(UpdateTarget::Bump(commits_bump));
  };

  match raw_target.to_ascii_lowercase().as_str() {
    "major" => Ok(UpdateTarget::Bump(BumpLevel::Major)),
    "minor" => Ok(UpdateTarget::Bump(BumpLevel::Minor)),
    "patch" => Ok(UpdateTarget::Bump(BumpLevel::Patch)),
    _ => Ok(UpdateTarget::Exact(normalize_semver(raw_target)?)),
  }
}

fn detect_bump(from_tag: Option<&str>, config: &EffectiveConfig) -> Result<BumpLevel> {
  let commits = read_commits(from_tag, &config.tag_pattern)?;
  let filter = CommitFilter::new(&config.ignore_patterns)?;

  let bump = commits
    .into_iter()
    .filter(|commit| !filter.is_ignored(&commit.subject))
    .map(|commit| infer_bump(&commit.subject, &commit.body))
    .max()
    .unwrap_or(BumpLevel::Patch);

  Ok(bump)
}

fn cargo_version_item<'a>(doc: &'a mut toml_edit::DocumentMut, path: &Path) -> Result<&'a mut toml_edit::Item> {
  let package = doc.get("package").and_then(toml_edit::Item::as_table_like);
  let inherited = package
    .and_then(|package| package.get("version"))
    .and_then(|version| version.get("workspace"))
    .and_then(toml_edit::Item::as_bool)
    == Some(true);

  // An explicit package version takes precedence over workspace defaults.
  if package.is_some() && !inherited {
    return doc["package"]
      .get_mut("version")
      .filter(|version| version.as_str().is_some())
      .ok_or_else(|| anyhow!("No package version found in {}", path.display()));
  }

  doc
    .get_mut("workspace")
    .and_then(|workspace| workspace.get_mut("package"))
    .and_then(|package| package.get_mut("version"))
    .filter(|version| version.as_str().is_some())
    .ok_or_else(|| {
      anyhow!(
        "No [package] section found or no workspace package version found in {}",
        path.display()
      )
    })
}

pub fn update_cargo_toml_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let mut doc = content
    .parse::<toml_edit::DocumentMut>()
    .context(format!("Invalid TOML in {}", path.display()))?;

  let version = cargo_version_item(&mut doc, path)?;
  let current = version.as_str().expect("validated Cargo version");

  let next = resolve_target_version(normalize_semver(current)?, target);
  let next_string = next.to_string();
  let mut next_value = toml_edit::Value::from(next_string.clone());
  *next_value.decor_mut() = version.as_value().expect("validated Cargo version").decor().clone();
  *version = toml_edit::Item::Value(next_value);

  fs::write(path, doc.to_string()).context(format!("Cannot write {}", path.display()))?;

  // Let Cargo update workspace packages and lockfile references without
  // upgrading dependencies.
  if path.with_file_name("Cargo.lock").exists() {
    let result = (|| -> Result<()> {
      let output = Command::new("cargo")
        .args(["update", "--workspace", "--offline", "--manifest-path"])
        .arg(path)
        .output()
        .context("Cannot run Cargo to update Cargo.lock")?;

      if !output.status.success() {
        return Err(anyhow!(
          "Cannot update Cargo.lock: {}",
          String::from_utf8_lossy(&output.stderr)
        ));
      }

      Ok(())
    })();

    if let Err(error) = result {
      fs::write(path, content).context(format!("Cannot restore {}", path.display()))?;
      return Err(error);
    }
  }

  Ok(next_string)
}

fn read_cargo_toml_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let mut doc = content
    .parse::<toml_edit::DocumentMut>()
    .context(format!("Invalid TOML in {}", path.display()))?;

  let version = cargo_version_item(&mut doc, path)?;
  let current = version.as_str().expect("validated Cargo version");

  Ok(normalize_semver(current)?.to_string())
}

pub fn update_package_json_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let mut json: serde_json::Value =
    serde_json::from_str(&content).context(format!("Invalid JSON in {}", path.display()))?;

  let current = json
    .get("version")
    .and_then(|value| value.as_str())
    .ok_or(anyhow!("No 'version' field found in {}", path.display()))?;

  let next = resolve_target_version(normalize_semver(current)?, target);

  let object = json
    .as_object_mut()
    .ok_or(anyhow!("{} must contain a top-level object", path.display()))?;

  object.insert("version".to_string(), serde_json::Value::String(next.to_string()));

  fs::write(
    path,
    serde_json::to_string_pretty(&json).context("Cannot serialize package.json")? + "\n",
  )
  .context(format!("Cannot write {}", path.display()))?;

  Ok(next.to_string())
}

fn read_package_json_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let json: serde_json::Value =
    serde_json::from_str(&content).context(format!("Invalid JSON in {}", path.display()))?;

  let current = json
    .get("version")
    .and_then(|value| value.as_str())
    .ok_or(anyhow!("No 'version' field found in {}", path.display()))?;

  Ok(normalize_semver(current)?.to_string())
}

pub fn update_pyproject_toml_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let mut doc = content
    .parse::<toml_edit::DocumentMut>()
    .context(format!("Invalid TOML in {}", path.display()))?;

  if let Some(project_table) = doc.get("project").and_then(toml_edit::Item::as_table_like)
    && let Some(version) = project_table.get("version").and_then(toml_edit::Item::as_str)
  {
    let next = resolve_target_version(normalize_semver(version)?, target);
    let next_string = next.to_string();
    doc["project"]["version"] = toml_edit::value(next_string.clone());

    fs::write(path, doc.to_string()).context(format!("Cannot write {}", path.display()))?;

    return Ok(next_string);
  }

  if let Some(tool_table) = doc.get("tool").and_then(toml_edit::Item::as_table_like)
    && let Some(poetry_table) = tool_table.get("poetry").and_then(toml_edit::Item::as_table_like)
    && let Some(version) = poetry_table.get("version").and_then(toml_edit::Item::as_str)
  {
    let next = resolve_target_version(normalize_semver(version)?, target);
    let next_string = next.to_string();
    doc["tool"]["poetry"]["version"] = toml_edit::value(next_string.clone());

    fs::write(path, doc.to_string()).context(format!("Cannot write {}", path.display()))?;

    return Ok(next_string);
  }

  Err(anyhow!(
    "No supported version field found in {} (expected [project].version or [tool.poetry].version)",
    path.display()
  ))
}

fn read_pyproject_toml_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let doc = content
    .parse::<toml_edit::DocumentMut>()
    .context(format!("Invalid TOML in {}", path.display()))?;

  if let Some(project_table) = doc.get("project").and_then(toml_edit::Item::as_table_like)
    && let Some(version) = project_table.get("version").and_then(toml_edit::Item::as_str)
  {
    return Ok(normalize_semver(version)?.to_string());
  }

  if let Some(tool_table) = doc.get("tool").and_then(toml_edit::Item::as_table_like)
    && let Some(poetry_table) = tool_table.get("poetry").and_then(toml_edit::Item::as_table_like)
    && let Some(version) = poetry_table.get("version").and_then(toml_edit::Item::as_str)
  {
    return Ok(normalize_semver(version)?.to_string());
  }

  Err(anyhow!(
    "No supported version field found in {} (expected [project].version or [tool.poetry].version)",
    path.display()
  ))
}

pub fn find_gemspec_path() -> Result<PathBuf> {
  let entries = fs::read_dir(".").context("Cannot read current directory")?;

  for entry in entries {
    let path = entry.context("Cannot read directory entry")?.path();
    if path.extension().and_then(|ext| ext.to_str()) == Some("gemspec") {
      return Ok(path);
    }
  }

  Err(anyhow!("No .gemspec file found in current directory"))
}

pub fn update_gemspec_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let re = Regex::new(r#"^(?P<indent>\s*spec\.version\s*=\s*["'])(?P<version>[^"']+)(?P<suffix>["']\s*)$"#)
    .expect("gemspec version regex must compile");

  let mut lines = Vec::new();
  let mut updated: Option<String> = None;

  for line in content.lines() {
    if updated.is_none()
      && let Some(captures) = re.captures(line)
    {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse spec.version in {}", path.display()))?;
      let next = resolve_target_version(normalize_semver(current)?, target);
      let prefix = captures.name("indent").map(|m| m.as_str()).unwrap_or("");
      let suffix = captures.name("suffix").map(|m| m.as_str()).unwrap_or("");

      lines.push(format!("{prefix}{next}{suffix}"));
      updated = Some(next.to_string());
      continue;
    }

    lines.push(line.to_string());
  }

  let updated = updated.ok_or(anyhow!("No spec.version assignment found in {}", path.display()))?;
  fs::write(path, format!("{}\n", lines.join("\n"))).context(format!("Cannot write {}", path.display()))?;

  Ok(updated)
}

fn read_gemspec_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let re = Regex::new(r#"^\s*spec\.version\s*=\s*["'](?P<version>[^"']+)["']\s*$"#)
    .expect("gemspec version regex must compile");

  for line in content.lines() {
    if let Some(captures) = re.captures(line) {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse spec.version in {}", path.display()))?;
      return Ok(normalize_semver(current)?.to_string());
    }
  }

  Err(anyhow!("No spec.version assignment found in {}", path.display()))
}

pub fn update_plain_version_file(path: &Path, target: &UpdateTarget, tag_pattern: &str) -> Result<String> {
  let current = if path.exists() {
    normalize_semver(&fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?)?
  } else {
    latest_tag_version(tag_pattern)?
  };

  let next = resolve_target_version(current, target);
  fs::write(path, format!("{}\n", next)).context(format!("Cannot write {}", path.display()))?;

  Ok(next.to_string())
}

fn read_plain_version_file(path: &Path, tag_pattern: &str) -> Result<String> {
  let current = if path.exists() {
    normalize_semver(&fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?)?
  } else {
    latest_tag_version(tag_pattern)?
  };

  Ok(current.to_string())
}

pub fn update_mix_exs_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let version_line = Regex::new(r#"^(?P<prefix>\s*version:\s*["'])(?P<version>[^"']+)(?P<suffix>["']\s*,?\s*)$"#)
    .expect("mix.exs version regex must compile");

  let mut lines = Vec::new();
  let mut updated: Option<String> = None;

  for line in content.lines() {
    if updated.is_none()
      && let Some(captures) = version_line.captures(line)
    {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse version in {}", path.display()))?;
      let next = resolve_target_version(normalize_semver(current)?, target);
      let prefix = captures.name("prefix").map(|m| m.as_str()).unwrap_or("");
      let suffix = captures.name("suffix").map(|m| m.as_str()).unwrap_or("");

      lines.push(format!("{prefix}{next}{suffix}"));
      updated = Some(next.to_string());
      continue;
    }

    lines.push(line.to_string());
  }

  let updated = updated.ok_or(anyhow!("No version: field found in {}", path.display()))?;
  fs::write(path, format!("{}\n", lines.join("\n"))).context(format!("Cannot write {}", path.display()))?;

  Ok(updated)
}

fn read_mix_exs_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let version_line =
    Regex::new(r#"^\s*version:\s*["'](?P<version>[^"']+)["'],?\s*$"#).expect("mix.exs version regex must compile");

  for line in content.lines() {
    if let Some(captures) = version_line.captures(line) {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse version in {}", path.display()))?;
      return Ok(normalize_semver(current)?.to_string());
    }
  }

  Err(anyhow!("No version: field found in {}", path.display()))
}

pub fn update_pubspec_yaml_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let mut parsed: serde_yaml::Value =
    serde_yaml::from_str(&content).context(format!("Invalid YAML in {}", path.display()))?;

  let current = parsed
    .get("version")
    .and_then(serde_yaml::Value::as_str)
    .ok_or(anyhow!("No 'version' field found in {}", path.display()))?;

  let next = resolve_target_version(normalize_semver(current)?, target);

  let map = parsed
    .as_mapping_mut()
    .ok_or(anyhow!("{} must contain a top-level mapping", path.display()))?;

  map.insert(
    serde_yaml::Value::String("version".to_string()),
    serde_yaml::Value::String(next.to_string()),
  );

  fs::write(
    path,
    serde_yaml::to_string(&parsed).context("Cannot serialize pubspec.yaml")?,
  )
  .context(format!("Cannot write {}", path.display()))?;

  Ok(next.to_string())
}

fn read_pubspec_yaml_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let parsed: serde_yaml::Value =
    serde_yaml::from_str(&content).context(format!("Invalid YAML in {}", path.display()))?;

  let current = parsed
    .get("version")
    .and_then(serde_yaml::Value::as_str)
    .ok_or(anyhow!("No 'version' field found in {}", path.display()))?;

  if !parsed.is_mapping() {
    return Err(anyhow!("{} must contain a top-level mapping", path.display()));
  }

  Ok(normalize_semver(current)?.to_string())
}

pub fn update_package_swift_version(path: &Path, target: &UpdateTarget) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let variable_line =
    Regex::new(r#"^(?P<prefix>\s*(?:let|var)\s+version\s*=\s*["'])(?P<version>[^"']+)(?P<suffix>["']\s*)$"#)
      .expect("Package.swift variable regex must compile");
  let argument_line = Regex::new(r#"^(?P<prefix>\s*version\s*:\s*["'])(?P<version>[^"']+)(?P<suffix>["']\s*,?\s*)$"#)
    .expect("Package.swift argument regex must compile");

  let mut lines = Vec::new();
  let mut updated: Option<String> = None;

  for line in content.lines() {
    if updated.is_none()
      && let Some(captures) = variable_line.captures(line).or_else(|| argument_line.captures(line))
    {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse version in {}", path.display()))?;
      let next = resolve_target_version(normalize_semver(current)?, target);
      let prefix = captures.name("prefix").map(|m| m.as_str()).unwrap_or("");
      let suffix = captures.name("suffix").map(|m| m.as_str()).unwrap_or("");

      lines.push(format!("{prefix}{next}{suffix}"));
      updated = Some(next.to_string());
      continue;
    }

    lines.push(line.to_string());
  }

  let updated = updated.ok_or_else(|| {
    anyhow!(
      "No supported version assignment found in {} (expected let/var version = \"x.y.z\" or version: \"x.y.z\")",
      path.display()
    )
  })?;

  fs::write(path, format!("{}\n", lines.join("\n"))).context(format!("Cannot write {}", path.display()))?;

  Ok(updated)
}

fn read_package_swift_version(path: &Path) -> Result<String> {
  let content = fs::read_to_string(path).context(format!("Cannot read {}", path.display()))?;
  let variable_line = Regex::new(r#"^\s*(?:let|var)\s+version\s*=\s*["'](?P<version>[^"']+)["']\s*$"#)
    .expect("Package.swift variable regex must compile");
  let argument_line = Regex::new(r#"^\s*version\s*:\s*["'](?P<version>[^"']+)["'],?\s*$"#)
    .expect("Package.swift argument regex must compile");

  for line in content.lines() {
    if let Some(captures) = variable_line.captures(line).or_else(|| argument_line.captures(line)) {
      let current = captures
        .name("version")
        .map(|m| m.as_str())
        .ok_or(anyhow!("Cannot parse version in {}", path.display()))?;
      return Ok(normalize_semver(current)?.to_string());
    }
  }

  Err(anyhow!(
    "No supported version assignment found in {} (expected let/var version = \"x.y.z\" or version: \"x.y.z\")",
    path.display()
  ))
}

fn commit_updated_paths(paths: &[PathBuf], commit_message: &str) -> Result<()> {
  let repo = Repository::discover(".").context("Failed to discover git repository")?;

  let workdir = repo.workdir().ok_or(anyhow!("Repository has no working directory"))?;

  // git2 requires worktree-relative paths without a leading ./, while discovery
  // helpers may return absolute paths or paths prefixed with the current
  // directory.
  let paths_to_stage = paths
    .iter()
    .map(|path| {
      if path.is_absolute() {
        return path
          .strip_prefix(workdir)
          .context(format!("Path {} is outside repository", path.display()))
          .map(Path::to_path_buf);
      }

      Ok(path.strip_prefix(".").unwrap_or(path).to_path_buf())
    })
    .collect::<Result<Vec<_>>>()?;

  let mut index = repo.index().context("Cannot open git index")?;

  let mut options = StatusOptions::new();
  options.include_untracked(false).recurse_untracked_dirs(false);
  let statuses = repo.statuses(Some(&mut options)).context("Failed to read git status")?;

  // Preserve the existing auto-commit behavior: include all tracked dirty
  // files, not only the version files explicitly touched by this command.
  for entry in statuses.iter() {
    let Some(path) = entry.path() else {
      continue;
    };

    let status = entry.status();
    let path = Path::new(path);

    if status.contains(Status::WT_DELETED) || status.contains(Status::INDEX_DELETED) {
      index
        .remove_path(path)
        .context(format!("Cannot stage removal of {}", path.display()))?;
    } else {
      index
        .add_path(path)
        .context(format!("Cannot stage {}", path.display()))?;
    }
  }

  for path_to_stage in paths_to_stage {
    index
      .add_path(&path_to_stage)
      .context(format!("Cannot stage {}", path_to_stage.display()))?;
  }
  index.write().context("Cannot write git index")?;

  let tree_id = index.write_tree().context("Cannot write git tree")?;
  let tree = repo.find_tree(tree_id).context("Cannot find git tree")?;

  let signature = repo
    .signature()
    .or_else(|_| Signature::now("cambi", "cambi@localhost"))
    .context("Cannot build git signature")?;

  let mut parents = Vec::new();
  if let Some(oid) = repo.head().ok().and_then(|head| head.target()) {
    parents.push(repo.find_commit(oid).context("Cannot find HEAD commit")?);
  }

  let parent_refs = parents.iter().collect::<Vec<_>>();
  repo
    .commit(
      Some("HEAD"),
      &signature,
      &signature,
      commit_message,
      &tree,
      &parent_refs,
    )
    .context("Cannot create git commit")?;

  Ok(())
}

fn tag_name_for_version(version: &str, tag_pattern: &str) -> Result<String> {
  let regex = Regex::new(tag_pattern).context(format!("Invalid tag regex pattern: {tag_pattern}"))?;

  let mut generated = Vec::new();

  let raw_pattern = tag_pattern.strip_prefix('^').unwrap_or(tag_pattern);
  let raw_pattern = raw_pattern.strip_suffix('$').unwrap_or(raw_pattern);
  let semver_pattern = r"\d+\.\d+\.\d+";

  if let Some((raw_prefix, raw_suffix)) = raw_pattern.split_once(semver_pattern) {
    // Derive the tag shape from simple semver regexes, then fall back to common
    // v-prefixed and plain versions below.
    let unescape = |raw: &str| {
      let mut out = String::new();
      let mut chars = raw.chars();

      while let Some(ch) = chars.next() {
        if ch == '\\' {
          if let Some(next) = chars.next() {
            out.push(next);
          }
        } else {
          out.push(ch);
        }
      }

      out
    };

    generated.push(format!("{}{}{}", unescape(raw_prefix), version, unescape(raw_suffix)));
  }

  generated.push(format!("v{version}"));
  generated.push(version.to_string());

  generated
    .iter()
    .find(|candidate| regex.is_match(candidate))
    .cloned()
    .ok_or_else(|| {
      anyhow!(
        "Cannot derive tag from pattern '{}' for version {}",
        tag_pattern,
        version
      )
    })
}

fn tag_current_commit(version: &str, tag_pattern: &str) -> Result<()> {
  let tag_name = tag_name_for_version(version, tag_pattern)?;

  let repo = Repository::discover(".").context("Failed to discover git repository")?;
  let head = repo.head().context("Cannot resolve HEAD")?;
  let target = head.peel_to_commit().context("Cannot resolve HEAD commit")?;

  repo
    .tag_lightweight(&tag_name, target.as_object(), false)
    .context(format!("Cannot create git tag '{}'", tag_name))?;

  Ok(())
}

fn apply_update_target(target: &UpdateTarget, config: &EffectiveConfig) -> Result<(String, PathBuf)> {
  let cargo_toml = Path::new("Cargo.toml");
  if cargo_toml.exists() {
    return Ok((update_cargo_toml_version(cargo_toml, target)?, cargo_toml.to_path_buf()));
  }

  let package_json = Path::new("package.json");
  if package_json.exists() {
    return Ok((
      update_package_json_version(package_json, target)?,
      package_json.to_path_buf(),
    ));
  }

  let pyproject_toml = Path::new("pyproject.toml");
  if pyproject_toml.exists() {
    return Ok((
      update_pyproject_toml_version(pyproject_toml, target)?,
      pyproject_toml.to_path_buf(),
    ));
  }

  if let Ok(gemspec_path) = find_gemspec_path() {
    return Ok((update_gemspec_version(&gemspec_path, target)?, gemspec_path));
  }

  let mix_exs = Path::new("mix.exs");
  if mix_exs.exists() {
    return Ok((update_mix_exs_version(mix_exs, target)?, mix_exs.to_path_buf()));
  }

  let pubspec_yaml = Path::new("pubspec.yaml");
  if pubspec_yaml.exists() {
    return Ok((
      update_pubspec_yaml_version(pubspec_yaml, target)?,
      pubspec_yaml.to_path_buf(),
    ));
  }

  let package_swift = Path::new("Package.swift");
  if package_swift.exists() {
    return Ok((
      update_package_swift_version(package_swift, target)?,
      package_swift.to_path_buf(),
    ));
  }

  let version_lower = Path::new("version");
  if version_lower.exists() {
    return Ok((
      update_plain_version_file(version_lower, target, &config.tag_pattern)?,
      version_lower.to_path_buf(),
    ));
  }

  let version_upper = Path::new("VERSION");
  if version_upper.exists() {
    return Ok((
      update_plain_version_file(version_upper, target, &config.tag_pattern)?,
      version_upper.to_path_buf(),
    ));
  }

  Err(anyhow!(
    "No supported package file found (Cargo.toml, package.json, pyproject.toml, *.gemspec, mix.exs, pubspec.yaml, \
     Package.swift, or version/VERSION)"
  ))
}

fn read_update_target(target: &UpdateTarget, config: &EffectiveConfig) -> Result<(String, PathBuf)> {
  let (current, path) = read_project_version(config)?;
  Ok((
    resolve_target_version(normalize_semver(&current)?, target).to_string(),
    path,
  ))
}

fn read_project_version(config: &EffectiveConfig) -> Result<(String, PathBuf)> {
  let cargo_toml = Path::new("Cargo.toml");
  if cargo_toml.exists() {
    return Ok((read_cargo_toml_version(cargo_toml)?, cargo_toml.to_path_buf()));
  }

  let package_json = Path::new("package.json");
  if package_json.exists() {
    return Ok((read_package_json_version(package_json)?, package_json.to_path_buf()));
  }

  let pyproject_toml = Path::new("pyproject.toml");
  if pyproject_toml.exists() {
    return Ok((
      read_pyproject_toml_version(pyproject_toml)?,
      pyproject_toml.to_path_buf(),
    ));
  }

  if let Ok(gemspec_path) = find_gemspec_path() {
    return Ok((read_gemspec_version(&gemspec_path)?, gemspec_path));
  }

  let mix_exs = Path::new("mix.exs");
  if mix_exs.exists() {
    return Ok((read_mix_exs_version(mix_exs)?, mix_exs.to_path_buf()));
  }

  let pubspec_yaml = Path::new("pubspec.yaml");
  if pubspec_yaml.exists() {
    return Ok((read_pubspec_yaml_version(pubspec_yaml)?, pubspec_yaml.to_path_buf()));
  }

  let package_swift = Path::new("Package.swift");
  if package_swift.exists() {
    return Ok((read_package_swift_version(package_swift)?, package_swift.to_path_buf()));
  }

  let version_lower = Path::new("version");
  if version_lower.exists() {
    return Ok((
      read_plain_version_file(version_lower, &config.tag_pattern)?,
      version_lower.to_path_buf(),
    ));
  }

  let version_upper = Path::new("VERSION");
  if version_upper.exists() {
    return Ok((
      read_plain_version_file(version_upper, &config.tag_pattern)?,
      version_upper.to_path_buf(),
    ));
  }

  Err(anyhow!(
    "No supported package file found (Cargo.toml, package.json, pyproject.toml, *.gemspec, mix.exs, pubspec.yaml, \
     Package.swift, or version/VERSION)"
  ))
}

pub fn execute_version(version_args: &VersionArgs, config: &EffectiveConfig) -> Result<()> {
  let current = if let Some(from_tag) = version_args.from_tag.as_deref() {
    normalize_semver(from_tag)?
  } else {
    latest_tag_version(&config.tag_pattern)?
  };

  println!("{}", current);
  Ok(())
}

pub fn execute_semver(semver_args: &SemverArgs, config: &EffectiveConfig) -> Result<()> {
  let bump = detect_bump(semver_args.from_tag.as_deref(), config)?;
  println!("{}", bump.as_str());

  Ok(())
}

pub fn execute_commit(commit_args: &CommitArgs, config: &EffectiveConfig) -> Result<()> {
  let (version, version_path) = read_project_version(config)?;
  let commit_message = commit_args
    .commit_message
    .as_deref()
    .unwrap_or("chore: Updated version.");
  let mut paths = vec![version_path];

  if paths[0] == Path::new("Cargo.toml") && Path::new("Cargo.lock").exists() {
    paths.push(PathBuf::from("Cargo.lock"));
  }

  // A separate update may have created an untracked changelog. Include it just
  // as update --changelog --commit would, without regenerating its contents.
  if Path::new("CHANGELOG.md").exists() {
    paths.push(PathBuf::from("CHANGELOG.md"));
  }

  if commit_args.dry_run {
    println!("dry-run: would commit tracked changes and release files with message '{commit_message}'");
    if commit_args.tag {
      let tag_name = tag_name_for_version(&version, &config.tag_pattern)?;
      println!("dry-run: would create tag {tag_name}");
    }
    return Ok(());
  }

  commit_updated_paths(&paths, commit_message)?;
  if commit_args.tag {
    tag_current_commit(&version, &config.tag_pattern)?;
  }

  println!("Committed version {version}.");
  Ok(())
}

pub fn execute_update(update_args: &UpdateArgs, config: &EffectiveConfig) -> Result<()> {
  let detected_bump = detect_bump(update_args.from_tag.as_deref(), config)?;
  let target = parse_update_target(update_args.target.as_deref(), detected_bump)?;
  let (target_version, target_path) = read_update_target(&target, config)?;

  if update_args.show {
    println!("{target_version}");
    return Ok(());
  }

  if update_args.changelog {
    let changelog_args = ChangelogArgs {
      target: Some(target_version.clone()),
      rebuild: false,
      include_ignore_patterns: update_args.include_ignore_patterns,
      commit: false,
      commit_message: None,
      dry_run: update_args.dry_run,
    };

    // CHANGELOG.md is generated before the version file is written so its
    // section can target the same computed version in dry-run and real modes.
    execute_changelog_command(&changelog_args, config)?;
  }

  let (updated, updated_path) = if update_args.dry_run {
    (target_version, target_path)
  } else {
    apply_update_target(&target, config)?
  };

  if update_args.dry_run {
    println!("dry-run: would update {} to {}", updated_path.display(), updated);

    if update_args.commit {
      let commit_message = update_args
        .commit_message
        .as_deref()
        .unwrap_or("chore: Updated version.");
      let mut updated_paths = vec![updated_path.display().to_string()];

      if updated_path == Path::new("Cargo.toml") && Path::new("Cargo.lock").exists() {
        updated_paths.push("Cargo.lock".to_string());
      }

      if update_args.changelog {
        updated_paths.push("CHANGELOG.md".to_string());
      }

      println!(
        "dry-run: would commit {} with message '{}'",
        updated_paths.join(", "),
        commit_message
      );

      if update_args.tag {
        let tag_name = tag_name_for_version(&updated, &config.tag_pattern)?;
        println!("dry-run: would create tag {tag_name}");
      }
    }

    println!("Updated version to {}.", updated);
    return Ok(());
  }

  if update_args.commit {
    let commit_message = update_args
      .commit_message
      .as_deref()
      .unwrap_or("chore: Updated version.");
    let mut updated_paths = vec![updated_path];

    if updated_paths[0] == Path::new("Cargo.toml") && Path::new("Cargo.lock").exists() {
      updated_paths.push(PathBuf::from("Cargo.lock"));
    }

    if update_args.changelog {
      updated_paths.push(PathBuf::from("CHANGELOG.md"));
    }

    commit_updated_paths(&updated_paths, commit_message)?;

    if update_args.tag {
      tag_current_commit(&updated, &config.tag_pattern)?;
    }
  }

  println!("Updated version to {}.", updated);

  Ok(())
}
