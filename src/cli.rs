use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(clap::Args, Debug)]
pub struct SemverArgs {
  /// Override start tag instead of auto-detecting latest version tag.
  #[arg(long, short = 'f')]
  pub from_tag: Option<String>,
}

#[derive(clap::Args, Debug)]
pub struct VersionArgs {
  /// Override start tag instead of auto-detecting latest version tag.
  #[arg(long, short = 'f')]
  pub from_tag: Option<String>,
}

#[derive(clap::Args, Debug, Default)]
pub struct UpdateArgs {
  /// Optional explicit update target (major|minor|patch or a semver like 1.2.3
  /// / v1.2.3).
  pub target: Option<String>,

  /// Override start tag instead of auto-detecting latest version tag.
  #[arg(long, short = 'f')]
  pub from_tag: Option<String>,

  /// Update CHANGELOG.md before updating the version file.
  #[arg(long, short = 'l')]
  pub changelog: bool,

  /// Include chore commits and commits matching ignore patterns in the
  /// changelog.
  #[arg(long, short = 'i', requires = "changelog")]
  pub include_ignore_patterns: bool,

  /// Auto-commit updated version file.
  #[arg(long, short = 'o')]
  pub commit: bool,

  /// Custom commit message (requires --commit).
  #[arg(long, short = 'm', requires = "commit", value_name = "MESSAGE")]
  pub commit_message: Option<String>,

  /// Create a tag for the new version (requires --commit).
  #[arg(long, short = 't', requires = "commit")]
  pub tag: bool,

  /// Preview changes without writing files.
  #[arg(long, short = 'd')]
  pub dry_run: bool,

  /// Show the computed version without updating files.
  #[arg(long, short = 's')]
  pub show: bool,
}

#[derive(clap::Args, Debug, Default)]
pub struct CommitArgs {
  /// Custom commit message.
  #[arg(long, short = 'm', value_name = "MESSAGE")]
  pub commit_message: Option<String>,

  /// Create a tag for the version already written in the project file.
  #[arg(long, short = 't')]
  pub tag: bool,

  /// Preview commit and tag actions without writing files.
  #[arg(long, short = 'd')]
  pub dry_run: bool,
}

#[derive(clap::Args, Debug, Default)]
pub struct ChangelogArgs {
  /// Optional explicit changelog target (major|minor|patch or a semver like
  /// 1.2.3 / v1.2.3).
  #[arg(conflicts_with = "rebuild")]
  pub target: Option<String>,

  /// Regenerate CHANGELOG.md from the first commit.
  #[arg(long, short = 'r')]
  pub rebuild: bool,

  /// Include chore commits and commits matching ignore patterns.
  #[arg(long, short = 'i')]
  pub include_ignore_patterns: bool,

  /// Auto-commit if CHANGELOG.md is the only changed file.
  #[arg(long, short = 'o')]
  pub commit: bool,

  /// Custom commit message (requires --commit).
  #[arg(long, short = 'm', requires = "commit", value_name = "MESSAGE")]
  pub commit_message: Option<String>,

  /// Preview changes without writing files.
  #[arg(long, short = 'd')]
  pub dry_run: bool,
}

#[derive(clap::Args, Debug, Default)]
pub struct ReleaseArgs {
  /// Optional explicit release target (major|minor|patch or a semver like
  /// 1.2.3 / v1.2.3).
  #[arg(conflicts_with = "rebuild")]
  pub target: Option<String>,

  /// Delete/recreate releases from scratch.
  #[arg(long, short = 'r', conflicts_with = "notes_only")]
  pub rebuild: bool,

  /// Include chore commits and commits matching ignore patterns in release
  /// notes.
  #[arg(long, short = 'i')]
  pub include_ignore_patterns: bool,

  /// Print only the notes that would be used for the release body.
  #[arg(
    long,
    short = 'n',
    conflicts_with = "rebuild",
    conflicts_with = "token",
    conflicts_with = "owner",
    conflicts_with = "repo",
    conflicts_with = "dry_run"
  )]
  pub notes_only: bool,

  /// Override GitHub token.
  #[arg(long, short = 't', conflicts_with = "notes_only")]
  pub token: Option<String>,

  /// Override GitHub owner/organization.
  #[arg(long, short = 'o', conflicts_with = "notes_only")]
  pub owner: Option<String>,

  /// Override GitHub repository.
  #[arg(long, short = 'u', conflicts_with = "notes_only")]
  pub repo: Option<String>,

  /// Preview release actions without API calls.
  #[arg(long, short = 'd', conflicts_with = "notes_only")]
  pub dry_run: bool,

  /// Mark the GitHub release as a pre-release (requires positional target).
  #[arg(long, short = 'a', conflicts_with = "notes_only")]
  pub prerelease: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
  /// Print the current version.
  #[command(alias = "v")]
  Version(VersionArgs),
  /// Compute the next semantic bump type.
  #[command(alias = "s")]
  Semver(SemverArgs),
  /// Update project version files based on detected or explicit target.
  #[command(alias = "u")]
  Update(UpdateArgs),
  /// Commit tracked changes and existing release files without updating them.
  Commit(CommitArgs),
  /// Update CHANGELOG.md with the next release section.
  #[command(alias = "c")]
  Changelog(ChangelogArgs),
  /// Publish releases on GitHub from git history derived by tags.
  #[command(alias = "r")]
  Release(ReleaseArgs),
}

impl Command {
  pub fn name(&self) -> &'static str {
    match self {
      Self::Version(_) => "version",
      Self::Semver(_) => "semver",
      Self::Update(_) => "update",
      Self::Commit(_) => "commit",
      Self::Changelog(_) => "changelog",
      Self::Release(_) => "release",
    }
  }
}

#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Args {
  /// Optional explicit config file path.
  #[arg(long, short = 'c', global = true)]
  pub config: Option<PathBuf>,

  /// Override the release tag matcher regex.
  #[arg(long, short = 'p', global = true)]
  pub tag_pattern: Option<String>,

  /// Enable verbose output.
  #[arg(long, short, global = true)]
  pub verbose: bool,

  #[command(subcommand)]
  pub command: Command,
}
