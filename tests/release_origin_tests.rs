mod common;

use std::fs;

use assert_cmd::Command;
use predicates::prelude::*;

use crate::common::{git, init_repo};

#[test]
fn release_dry_run_falls_back_to_origin() {
  for url in [
    "https://github.com/octo/my.repo.git",
    "https://github.com/octo/my.repo",
    "git@github.com:octo/my.repo.git",
    "ssh://git@github.com/octo/my.repo.git",
  ] {
    let repo = init_repo();
    git(repo.path(), &["remote", "add", "origin", url]);

    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args(["release", "1.2.3", "--dry-run"]);
    cmd
      .assert()
      .success()
      .stdout(predicate::str::contains("for octo/my.repo\n"));
  }
}

#[test]
fn release_dry_run_falls_back_to_origin_with_unusable_manifests() {
  for (file, content) in [
    ("Cargo.toml", "[package]\nname=\"fixture\"\n"),
    ("package.json", "{\"repository\":\"https://example.com/octo/repo\"}"),
    ("package.json", "invalid json"),
  ] {
    let repo = init_repo();
    fs::write(repo.path().join(file), content).expect("write manifest");
    git(
      repo.path(),
      &["remote", "add", "origin", "git@github.com:octo/remote.git"],
    );

    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args(["release", "1.2.3", "--dry-run"]);
    cmd
      .assert()
      .success()
      .stdout(predicate::str::contains("for octo/remote\n"));
  }
}

#[test]
fn release_dry_run_preserves_configuration_and_manifest_precedence_over_origin() {
  for (file, content) in [
    (
      "Cargo.toml",
      "[package]\nrepository=\"https://github.com/octo/manifest\"\n",
    ),
    ("package.json", "{\"repository\":\"https://github.com/octo/manifest\"}"),
  ] {
    let repo = init_repo();
    fs::write(repo.path().join(file), content).expect("write manifest");
    git(
      repo.path(),
      &["remote", "add", "origin", "git@github.com:octo/remote.git"],
    );

    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args(["release", "1.2.3", "--dry-run"]);
    cmd
      .assert()
      .success()
      .stdout(predicate::str::contains("for octo/manifest\n"));

    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args([
      "release",
      "1.2.3",
      "--dry-run",
      "--owner",
      "explicit",
      "--repo",
      "configured",
    ]);
    cmd
      .assert()
      .success()
      .stdout(predicate::str::contains("for explicit/configured\n"));
  }
}

#[test]
fn release_dry_run_discovers_origin_from_subdirectories() {
  let repo = init_repo();
  git(
    repo.path(),
    &["remote", "add", "origin", "https://github.com/octo/remote.git"],
  );
  let subdirectory = repo.path().join("nested");
  fs::create_dir(&subdirectory).expect("create subdirectory");

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd.current_dir(subdirectory).args(["release", "1.2.3", "--dry-run"]);
  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains("for octo/remote\n"));
}

#[test]
fn release_dry_run_rejects_missing_or_non_github_origin() {
  for url in [None, Some("https://example.com/octo/repo.git")] {
    let repo = init_repo();
    if let Some(url) = url {
      git(repo.path(), &["remote", "add", "origin", url]);
    }

    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args(["release", "1.2.3", "--dry-run"]);
    cmd
      .assert()
      .failure()
      .stderr(predicate::str::contains("Cannot determine GitHub owner/repo"));
  }
}
