use cambi::cli::{Args, Command};
use clap::Parser;

#[test]
fn command_name_is_reported() {
  let args = Args::parse_from(["cambi", "version"]);
  assert_eq!(args.command.name(), "version");

  let args = Args::parse_from(["cambi", "semver"]);
  assert_eq!(args.command.name(), "semver");

  let args = Args::parse_from(["cambi", "update"]);
  assert_eq!(args.command.name(), "update");

  let args = Args::parse_from(["cambi", "commit"]);
  assert_eq!(args.command.name(), "commit");

  let args = Args::parse_from(["cambi", "changelog"]);
  assert_eq!(args.command.name(), "changelog");

  let args = Args::parse_from(["cambi", "release"]);
  assert_eq!(args.command.name(), "release");
}

#[test]
fn release_conflicts_are_enforced() {
  let parsed = Args::try_parse_from(["cambi", "release", "--notes-only", "--rebuild"]);
  assert!(parsed.is_err());

  let parsed = Args::try_parse_from(["cambi", "release", "1.2.3", "--rebuild"]);
  assert!(parsed.is_err());
}

#[test]
fn commit_defaults_are_parsed() {
  let args = Args::parse_from(["cambi", "commit"]);
  match args.command {
    Command::Commit(commit_args) => {
      assert_eq!(commit_args.commit_message, None);
      assert!(!commit_args.tag);
      assert!(!commit_args.dry_run);
    }
    _ => panic!("expected commit command"),
  }
}

#[test]
fn commit_options_are_parsed() {
  for flags in [
    ["-m", "custom message", "-t", "-d"],
    ["--commit-message", "custom message", "--tag", "--dry-run"],
  ] {
    let args = Args::parse_from(["cambi", "commit"].into_iter().chain(flags));
    match args.command {
      Command::Commit(commit_args) => {
        assert_eq!(commit_args.commit_message.as_deref(), Some("custom message"));
        assert!(commit_args.tag);
        assert!(commit_args.dry_run);
      }
      _ => panic!("expected commit command"),
    }
  }
}

#[test]
fn commit_rejects_update_options() {
  for flag in ["minor", "--changelog", "--commit", "--from-tag", "--show"] {
    assert!(Args::try_parse_from(["cambi", "commit", flag]).is_err());
  }
}

#[test]
fn changelog_conflicts_are_enforced() {
  let parsed = Args::try_parse_from(["cambi", "changelog", "minor", "--rebuild"]);
  assert!(parsed.is_err());
}

#[test]
fn include_ignore_patterns_defaults_to_false_and_can_be_enabled() {
  for include in [false, true] {
    for command in ["changelog", "release", "update"] {
      let mut flags = vec!["cambi", command];
      if command == "update" {
        flags.push("--changelog");
      }
      if include {
        flags.push("--include-ignore-patterns");
      }

      let args = Args::parse_from(flags);
      let enabled = match args.command {
        Command::Changelog(args) => args.include_ignore_patterns,
        Command::Release(args) => args.include_ignore_patterns,
        Command::Update(args) => args.include_ignore_patterns,
        _ => panic!("expected a command that generates notes"),
      };
      assert_eq!(enabled, include);
    }
  }
}

#[test]
fn update_include_ignore_patterns_requires_changelog() {
  assert!(Args::try_parse_from(["cambi", "update", "--include-ignore-patterns"]).is_err());
  assert!(Args::try_parse_from(["cambi", "update", "-i"]).is_err());
}

#[test]
fn include_ignore_patterns_short_flag_is_parsed() {
  for command in ["changelog", "release", "update"] {
    let mut flags = vec!["cambi", command, "-i"];
    if command == "update" {
      flags.push("--changelog");
    }

    let args = Args::parse_from(flags);
    let enabled = match args.command {
      Command::Changelog(args) => args.include_ignore_patterns,
      Command::Release(args) => args.include_ignore_patterns,
      Command::Update(args) => args.include_ignore_patterns,
      _ => panic!("expected a command that generates notes"),
    };
    assert!(enabled);
  }
}

#[test]
fn changelog_dry_run_allows_commit_for_logging() {
  let args = Args::parse_from(["cambi", "changelog", "--commit", "--dry-run"]);

  match args.command {
    Command::Changelog(changelog_args) => {
      assert!(changelog_args.commit);
      assert!(changelog_args.dry_run);
    }
    _ => panic!("expected changelog command"),
  }
}

#[test]
fn changelog_commit_message_is_parsed() {
  let args = Args::parse_from(["cambi", "changelog", "--commit", "--commit-message", "custom message"]);

  match args.command {
    Command::Changelog(changelog_args) => {
      assert!(changelog_args.commit);
      assert_eq!(changelog_args.commit_message.as_deref(), Some("custom message"));
    }
    _ => panic!("expected changelog command"),
  }
}

#[test]
fn changelog_commit_without_message_is_parsed() {
  let args = Args::parse_from(["cambi", "changelog", "--commit"]);

  match args.command {
    Command::Changelog(changelog_args) => {
      assert!(changelog_args.commit);
      assert_eq!(changelog_args.commit_message, None);
    }
    _ => panic!("expected changelog command"),
  }
}

#[test]
fn changelog_commit_message_requires_commit() {
  let parsed = Args::try_parse_from(["cambi", "changelog", "--commit-message", "custom"]);
  assert!(parsed.is_err());
}

#[test]
fn version_from_tag_is_parsed() {
  let parsed = Args::try_parse_from(["cambi", "version", "--from-tag", "v1.2.3"]);
  assert!(parsed.is_ok());
}

#[test]
fn semver_rejects_current_flag() {
  let parsed = Args::try_parse_from(["cambi", "semver", "--current"]);
  assert!(parsed.is_err());
}

#[test]
fn update_target_is_parsed() {
  let args = Args::parse_from(["cambi", "update", "major"]);
  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.target.as_deref(), Some("major"));
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn update_changelog_is_parsed() {
  let args = Args::parse_from(["cambi", "update", "--changelog"]);

  match args.command {
    Command::Update(update_args) => {
      assert!(update_args.changelog);
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn update_commit_message_is_parsed() {
  let args = Args::parse_from([
    "cambi",
    "update",
    "major",
    "--commit",
    "--commit-message",
    "custom message",
  ]);

  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.target.as_deref(), Some("major"));
      assert!(update_args.commit);
      assert_eq!(update_args.commit_message.as_deref(), Some("custom message"));
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn update_commit_without_message_is_parsed() {
  let args = Args::parse_from(["cambi", "update", "major", "--commit"]);

  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.target.as_deref(), Some("major"));
      assert!(update_args.commit);
      assert_eq!(update_args.commit_message, None);
      assert!(!update_args.tag);
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn update_commit_message_requires_commit() {
  let parsed = Args::try_parse_from(["cambi", "update", "major", "--commit-message", "custom"]);
  assert!(parsed.is_err());
}

#[test]
fn update_tag_requires_commit() {
  let parsed = Args::try_parse_from(["cambi", "update", "--tag"]);
  assert!(parsed.is_err());
}

#[test]
fn update_tag_is_parsed_with_commit() {
  let args = Args::parse_from(["cambi", "update", "major", "--commit", "--tag"]);

  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.target.as_deref(), Some("major"));
      assert!(update_args.commit);
      assert!(update_args.tag);
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn update_short_flags_are_parsed() {
  let args = Args::parse_from(["cambi", "update", "major", "-l", "-o", "-m", "msg", "-t", "-d", "-s"]);

  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.target.as_deref(), Some("major"));
      assert!(update_args.commit);
      assert_eq!(update_args.commit_message.as_deref(), Some("msg"));
      assert!(update_args.changelog);
      assert!(update_args.tag);
      assert!(update_args.dry_run);
      assert!(update_args.show);
    }
    _ => panic!("expected update command"),
  }
}

#[test]
fn changelog_short_flags_are_parsed() {
  let args = Args::parse_from(["cambi", "changelog", "-o", "-m", "msg"]);

  match args.command {
    Command::Changelog(changelog_args) => {
      assert!(changelog_args.commit);
      assert_eq!(changelog_args.commit_message.as_deref(), Some("msg"));
    }
    _ => panic!("expected changelog command"),
  }
}

#[test]
fn changelog_target_is_parsed() {
  let args = Args::parse_from(["cambi", "changelog", "minor"]);

  match args.command {
    Command::Changelog(changelog_args) => {
      assert_eq!(changelog_args.target.as_deref(), Some("minor"));
    }
    _ => panic!("expected changelog command"),
  }
}

#[test]
fn release_target_is_parsed() {
  let args = Args::parse_from(["cambi", "release", "minor", "--prerelease"]);
  match args.command {
    Command::Release(release_args) => {
      assert_eq!(release_args.target.as_deref(), Some("minor"));
      assert!(release_args.prerelease);
    }
    _ => panic!("expected release command"),
  }
}

#[test]
fn release_prerelease_short_flag_is_parsed() {
  let args = Args::parse_from(["cambi", "release", "minor", "-a"]);
  match args.command {
    Command::Release(release_args) => {
      assert_eq!(release_args.target.as_deref(), Some("minor"));
      assert!(release_args.prerelease);
    }
    _ => panic!("expected release command"),
  }
}

#[test]
fn single_letter_command_aliases_are_parsed() {
  let args = Args::parse_from(["cambi", "v"]);
  assert_eq!(args.command.name(), "version");

  let args = Args::parse_from(["cambi", "s"]);
  assert_eq!(args.command.name(), "semver");

  let args = Args::parse_from(["cambi", "u"]);
  assert_eq!(args.command.name(), "update");

  let args = Args::parse_from(["cambi", "c"]);
  assert_eq!(args.command.name(), "changelog");

  let args = Args::parse_from(["cambi", "r"]);
  assert_eq!(args.command.name(), "release");
}

#[test]
fn single_letter_option_aliases_are_parsed() {
  let args = Args::parse_from([
    "cambi",
    "-c",
    "cambi.yml",
    "-p",
    "^v",
    "u",
    "-f",
    "v1.2.3",
    "minor",
    "-s",
  ]);

  assert_eq!(
    args.config.as_deref().map(|p| p.to_string_lossy().to_string()),
    Some("cambi.yml".to_string())
  );
  assert_eq!(args.tag_pattern.as_deref(), Some("^v"));

  match args.command {
    Command::Update(update_args) => {
      assert_eq!(update_args.from_tag.as_deref(), Some("v1.2.3"));
      assert_eq!(update_args.target.as_deref(), Some("minor"));
      assert!(update_args.show);
    }
    _ => panic!("expected update command"),
  }
}
