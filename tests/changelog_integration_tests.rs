mod common;

use std::fs;

use assert_cmd::Command;
use predicates::prelude::*;

use crate::common::{commit_with_date, create_repo, git};

#[test]
fn changelog_rebuild_dry_run_outputs_all_sections() {
  let repo = create_repo();

  fs::write(repo.path().join("src/lib.rs"), "pub fn a() { println!(\"x\"); }\n").expect("write feat file");
  commit_with_date(repo.path(), "feat: add output", "2026-02-22T10:00:00Z");
  git(repo.path(), &["tag", "v0.2.0"]);

  fs::write(repo.path().join("src/lib.rs"), "pub fn a() { println!(\"y\"); }\n").expect("write fix file");
  commit_with_date(repo.path(), "fix: tweak output", "2026-02-23T10:00:00Z");

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd
    .current_dir(repo.path())
    .args(["changelog", "--rebuild", "--dry-run"]);

  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains("### 2026-02-22 / 0.2.0"))
    .stdout(predicate::str::contains("### 2026-02-23 / 0.2.1"));
}

#[test]
fn changelog_rebuild_preserves_chore_only_versions_and_skips_ignored_pending_commits() {
  let repo = create_repo();
  fs::write(
    repo.path().join("src/lib.rs"),
    "pub fn a() { println!(\"release\"); }\n",
  )
  .expect("write chore file");
  commit_with_date(repo.path(), "chore: update dependencies", "2026-02-22T10:00:00Z");
  git(repo.path(), &["tag", "v3.0.0"]);

  fs::write(
    repo.path().join("src/lib.rs"),
    "pub fn a() { println!(\"pending\"); }\n",
  )
  .expect("write pending file");
  commit_with_date(repo.path(), "chore: internal cleanup", "2026-02-23T10:00:00Z");

  let expected =
    "### 2026-02-22 / 3.0.0\n\n- No user-facing changes.\n\n### 2026-01-01 / 0.1.0\n\n- No user-facing changes.\n";

  for _ in 0..2 {
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd.current_dir(repo.path()).args(["changelog", "--rebuild"]);
    cmd.assert().success();

    let changelog = fs::read_to_string(repo.path().join("CHANGELOG.md")).expect("read changelog");
    assert_eq!(changelog, expected);
  }
}

#[test]
fn changelog_rebuild_keeps_filtered_versions_with_custom_template() {
  let repo = create_repo();
  fs::write(
    repo.path().join("cambi.yml"),
    "ignore_patterns:\n  - '^docs:'\nchangelog_template: |\n  ## $VERSION ($DATE)\n\n  $COMMITS\n",
  )
  .expect("write config");
  commit_with_date(repo.path(), "docs: update guide", "2026-02-22T10:00:00Z");
  git(repo.path(), &["tag", "v0.1.1"]);

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd
    .current_dir(repo.path())
    .args(["changelog", "--rebuild", "--dry-run"]);
  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains(
      "## 0.1.1 (2026-02-22)\n\n- No user-facing changes.",
    ))
    .stdout(predicate::str::contains("docs: update guide").not());

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd
    .current_dir(repo.path())
    .args(["changelog", "--rebuild", "--dry-run", "--include-ignore-patterns"]);
  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains("- docs: update guide"))
    .stdout(predicate::str::contains("- chore: init"))
    .stdout(predicate::str::contains("No user-facing changes.").not());
}

#[test]
fn changelog_include_ignore_patterns_applies_to_pending_commits_and_bump() {
  let repo = create_repo();
  fs::write(repo.path().join("cambi.yml"), "ignore_patterns:\n  - '^feat:'\n").expect("write config");
  commit_with_date(repo.path(), "feat: add ignored feature", "2026-02-22T10:00:00Z");

  fs::write(
    repo.path().join("src/lib.rs"),
    "pub fn a() { println!(\"breaking\"); }\n",
  )
  .expect("write chore file");
  commit_with_date(repo.path(), "chore!: drop old runtime support", "2026-02-23T10:00:00Z");

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd.current_dir(repo.path()).args(["changelog", "--dry-run"]);
  cmd.assert().success().stdout("");
  assert!(!repo.path().join("CHANGELOG.md").exists());

  for rebuild in [false, true] {
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
    cmd
      .current_dir(repo.path())
      .args(["changelog", "--dry-run", "--include-ignore-patterns"]);
    if rebuild {
      cmd.arg("--rebuild");
    }

    cmd
      .assert()
      .success()
      .stdout(predicate::str::contains("### 2026-02-23 / 1.0.0"))
      .stdout(predicate::str::contains("- chore!: drop old runtime support"))
      .stdout(predicate::str::contains("- feat: add ignored feature"));
  }
}

#[test]
fn changelog_rebuild_without_tags_and_only_ignored_commits_stays_empty() {
  let repo = create_repo();
  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd.current_dir(repo.path()).args([
    "changelog",
    "--rebuild",
    "--dry-run",
    "--tag-pattern",
    "^no-matching-tags$",
  ]);
  cmd.assert().success().stdout("\n");
}

#[test]
fn changelog_with_commit_creates_git_commit() {
  let repo = create_repo();

  fs::write(
    repo.path().join("CHANGELOG.md"),
    "### 2026-01-01 / 0.1.0\n\n- chore: init\n",
  )
  .expect("seed changelog");
  crate::common::commit_with_date(repo.path(), "chore: seed changelog", "2026-01-02T00:00:00Z");

  fs::write(repo.path().join("src/lib.rs"), "pub fn a() { println!(\"x\"); }\n").expect("write feat file");
  commit_with_date(repo.path(), "feat: add output", "2026-02-22T10:00:00Z");

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd.current_dir(repo.path()).args(["changelog", "--commit"]);
  cmd.assert().success();

  let mut log_cmd = Command::new("git");
  log_cmd.current_dir(repo.path()).args(["log", "-1", "--pretty=%s"]);
  log_cmd
    .assert()
    .success()
    .stdout(predicate::str::contains("chore: Updated CHANGELOG.md."));
}

#[test]
fn changelog_with_custom_commit_message_uses_it() {
  let repo = create_repo();

  fs::write(
    repo.path().join("CHANGELOG.md"),
    "### 2026-01-01 / 0.1.0\n\n- chore: init\n",
  )
  .expect("seed changelog");
  crate::common::commit_with_date(repo.path(), "chore: seed changelog", "2026-01-02T00:00:00Z");

  fs::write(repo.path().join("src/lib.rs"), "pub fn a() { println!(\"x\"); }\n").expect("write feat file");
  commit_with_date(repo.path(), "feat: add output", "2026-02-22T10:00:00Z");

  let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("cambi"));
  cmd.current_dir(repo.path()).args([
    "changelog",
    "--commit",
    "--commit-message",
    "chore: custom changelog commit",
  ]);
  cmd.assert().success();

  let mut log_cmd = Command::new("git");
  log_cmd.current_dir(repo.path()).args(["log", "-1", "--pretty=%s"]);
  log_cmd
    .assert()
    .success()
    .stdout(predicate::str::contains("chore: custom changelog commit"));
}
