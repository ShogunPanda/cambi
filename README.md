# cambi

[![Version](https://img.shields.io/crates/v/cambi.svg)](https://crates.io/crates/cambi)
[![Dependencies](https://img.shields.io/librariesio/release/cargo/cambi)](https://libraries.io/cargo/cambi)

`cambi` is a tool that infers semantic version bumps from conventional commits, updates CHANGELOG.md, and manages GitHub releases.

It can:

- compute the next semantic bump (`major` / `minor` / `patch`),
- generate and maintain `CHANGELOG.md`,
- publish GitHub releases from git tag history.

Project page: https://sw.cowtech.it/cambi

## Features

- Conventional commit bump inference (`feat` => minor, breaking => major, default patch)
- Config layering (flags > env > config file > defaults)
- Changelog generation with optional custom template
- Changelog rebuild mode from tag history
- Optional changelog auto-commit
- GitHub release create/update/rebuild flows
- Notes-only mode (`release --notes-only`) to print generated notes locally
- Commit filtering with configurable ignore regexes

## Installation

### Prebuilt binaries

Download one of the prebuilt binaries for your platform, then make it executable:

- [Linux](https://github.com/ShogunPanda/cambi/releases/latest/download/cambi-linux)
- [macOS (Intel)](https://github.com/ShogunPanda/cambi/releases/latest/download/cambi-macos-intel)
- [macOS (Apple Silicon)](https://github.com/ShogunPanda/cambi/releases/latest/download/cambi-macos-arm)
- [Windows](https://github.com/ShogunPanda/cambi/releases/latest/download/cambi.exe)

Example:

```sh
curl -L -o cambi https://github.com/ShogunPanda/cambi/releases/latest/download/cambi-linux
chmod a+x cambi
```

### From source (Cargo)

```sh
cargo install cambi
```

## Usage

```text
cambi [OPTIONS] <COMMAND>
```

Global options:

- `-c, --config <CONFIG>`: optional explicit config file path
- `-p, --tag-pattern <TAG_PATTERN>`: override the release tag matcher regex
- `-v, --verbose`: enable verbose output
- `-h, --help`: print help
- `-V, --version`: print version

### Commands

- `version` (`v`): print the current version
- `semver` (`s`): compute semantic version information
- `update` (`u`): update project version files from detected or explicit target
- `commit`: commit tracked changes and existing release files without another version bump
- `changelog` (`c`): update `CHANGELOG.md` with the next release section
- `release` (`r`): publish releases on GitHub from git history derived by tags

#### `version` (`v`)

Print current version from the latest matching tag (or from `-f, --from-tag`).

```sh
cambi version
cambi v
cambi version --from-tag v1.2.3
```

Options:

- `-f, --from-tag <FROM_TAG>`: override start tag instead of auto-detecting latest version tag
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

#### `semver` (`s`)

Compute next bump type from commits since latest matching tag (or from `-f, --from-tag`).

```sh
cambi semver
cambi s
cambi semver --from-tag v1.2.3
```

Options:

- `-f, --from-tag <FROM_TAG>`: override start tag instead of auto-detecting latest version tag
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

#### `update` (`u`)

Update project version files. By default it infers the bump from commits. You can override detection by passing:

- a bump: `major`, `minor`, `patch`
- an exact semver: `1.2.3` or `v1.2.3`

```sh
cambi update
cambi u
cambi update major
cambi update 1.4.0
cambi update --commit
cambi update --commit --commit-message "chore: bump app version"
cambi update --commit --tag
cambi update --show
```

Options:

- `-f, --from-tag <FROM_TAG>`: override start tag instead of auto-detecting latest version tag
- `-l, --changelog`: update `CHANGELOG.md` before updating the version file
- `-i, --include-ignore-patterns`: include `chore` commits and otherwise ignored commits in the changelog (requires `--changelog`; does not change version detection)
- `-o, --commit`: commit all tracked changes and updated release files
- `-m, --commit-message <MESSAGE>`: custom commit message (requires `--commit`)
- `-t, --tag`: create a git tag for the updated version (requires `--commit`)
- `-d, --dry-run`: preview changes without writing files
- `-s, --show`: show the computed version without updating files
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

Supported update targets (first match wins):

- `Cargo.toml`
- `package.json`
- `pyproject.toml`
- `*.gemspec`
- `mix.exs`
- `pubspec.yaml`
- `Package.swift`
- `version` / `VERSION`

Cargo projects can use `package.version` or inherit `workspace.package.version`, including virtual workspaces.
An explicit `package.version` takes precedence. When `Cargo.lock` exists, Cargo synchronizes workspace package
versions offline without upgrading dependencies, before any commit or tag. Cargo must be available on `PATH`.
Dry runs and `--show` do not modify the manifest or lockfile.

#### `commit`

Commit changes after a separate version update, allowing scripts to run before committing:

```sh
cambi update -l
./update-generated-files
cambi commit -t
```

The command reads the version already written in the project file, using the same supported files and priority as
`update`. It does not bump the version or regenerate the changelog. Like `update --commit`, it stages all tracked
changes (including deletions), preserves already staged additions, and includes the version file and an existing
`CHANGELOG.md` even if they are new files. Other untracked files are not automatically added.

The default commit message is `chore: Updated version.`. With `--tag`, the tag points to the new commit and uses the
existing project version and configured tag pattern. No context is saved between commands: repeat any explicit
`--config` or `--tag-pattern` options when needed.

Options:

- `-m, --commit-message <MESSAGE>`: custom commit message
- `-t, --tag`: create a git tag for the existing project version
- `-d, --dry-run`: preview commit and tag actions without writing files
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

#### `changelog` (`c`)

Update `CHANGELOG.md` with the next pending release section.

```sh
cambi changelog
cambi changelog minor
cambi changelog 1.4.0
cambi c --dry-run
cambi changelog --commit
cambi changelog --commit --commit-message "chore: update release notes"
cambi changelog --rebuild
cambi changelog --rebuild --include-ignore-patterns
```

Options:

- positional `<TARGET>`: explicit changelog target (`major`, `minor`, `patch`, `1.2.3`, `v1.2.3`) overriding inferred bump (conflicts with `--rebuild`)
- `-r, --rebuild`: regenerate `CHANGELOG.md` from the first commit
- `-i, --include-ignore-patterns`: include `chore` commits and otherwise ignored commits
- `-o, --commit`: auto-commit if `CHANGELOG.md` is the only changed file
- `-m, --commit-message <MESSAGE>`: custom commit message (requires `--commit`)
- `-d, --dry-run`: preview changes without writing files
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

By default, changelog notes exclude `chore` commits, merge commits, and commits matching `ignore_patterns`.
Use `--include-ignore-patterns` to include all of them. Included pending commits also participate in changelog
version detection.

Rebuild keeps a section for every matching SemVer tag, even when no visible notes remain. Such sections contain
`- No user-facing changes.` and use the tagged commit's date. Ignored pending commits do not create a new section.

#### `release` (`r`)

Create/update GitHub releases from git tags and commits.

```sh
cambi release
cambi r --dry-run
cambi release --rebuild
cambi release --owner my-org --repo my-repo --token "$GH_RELEASE_TOKEN"
cambi release 1.2.3 --prerelease
cambi release --notes-only
```

Options:

- `-r, --rebuild`: delete/recreate releases from scratch
- `-n, --notes-only`: print only the notes that would be used for the release body
- `-i, --include-ignore-patterns`: include `chore` commits and otherwise ignored commits in release notes
- `-t, --token <TOKEN>`: override GitHub token
- `-o, --owner <OWNER>`: override GitHub owner/organization
- `-u, --repo <REPO>`: override GitHub repository
- `-d, --dry-run`: preview release actions without API calls
- `-a, --prerelease`: mark the GitHub release as a pre-release (requires positional target)
- `-c, --config <CONFIG>`
- `-p, --tag-pattern <TAG_PATTERN>`
- `-v, --verbose`
- `-h, --help`

Notes:

- release tags are `v`-prefixed (for example `v1.2.3`)
- release title omits `v` (for example `1.2.3`)
- `-n, --notes-only` conflicts with `--rebuild`, `--dry-run`, `--token`, `--owner`, `--repo`
- GitHub owner/repository detection checks explicit configuration first, then `Cargo.toml`, `package.json`,
  and finally the Git `origin` remote (HTTPS or SSH).

## Configuration

### Config files

- Global: `~/.config/cambi.yml`
- Local (project): `./cambi.yml`
- Explicit: `--config` / `-c` `path/to/file.yml`

Local config overlays global config.

### Environment variables

- `CAMBI_TOKEN` (preferred) / `GH_RELEASE_TOKEN`
- `CAMBI_OWNER`
- `CAMBI_REPO`
- `CAMBI_TAG_PATTERN`
- `CAMBI_CHANGELOG_TEMPLATE`
- `CAMBI_IGNORE_PATTERNS` (semicolon-separated regex list)
- `CAMBI_VERBOSE` (`1`, `true`, `yes`)

### Defaults

- Tag pattern: `^v\d+\.\d+\.\d+$`
- Ignore patterns:
  - ^.+: fixup$
  - ^.+: wip$
  - ^fixup: .+$
  - ^wip: .+$
  - ^fixup$
  - ^wip$
  - ^Merge .+$

### Example `cambi.yml`

```yaml
token: ghp_xxx
owner: my-org
repo: my-repo
tag_pattern: '^v\d+\.\d+\.\d+$'
ignore_patterns:
  - "^docs: .+$"
  - "^chore: .+$"
changelog_template: |
  ### $DATE / $VERSION

  $COMMITS
```

Template placeholders:

- `$DATE`
- `$VERSION`
- `$COMMITS` (already bullet-formatted)

## Contributing

- Check open issues/PRs first
- Fork and create a feature branch
- Add or update tests for behavior changes
- Open a PR

## License

Copyright (C) 2026 and above Shogun (shogun@cowtech.it).

Licensed under the ISC license.
