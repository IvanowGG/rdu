# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.1] - 2026-12-01

### Fixed

- The summary line says "1 hard link counted once" instead of "1 hard links".

## [1.1.0] - 2026-12-01

### Added

- `--by-ext [N]` shows total size and file count per file extension (also in `--json` as `extensions`).
- `--sort size|name|files` controls the order of entries inside each directory.
- Hard-linked files are counted once on Unix; the summary and JSON (`hardlinks`) report extra links.
- Integration tests for hard links and symlinks on Unix.

## [1.0.0] - 2026-12-01

### Added

- Parallel directory scan with rayon that never follows symlinks and counts unreadable entries.
- Size-sorted tree view with depth limit (`-d`), per-directory entry limit (`-n`), size bars,
  percentages and folded "… N more entries" rows.
- `--top N` and `--files-only` to list the largest files anywhere below the path.
- `--exclude` globs matched against names and relative paths, and `--no-hidden`.
- `--min-size` with human-readable input such as `500K` or `1.5GiB`.
- `--json` output pruned to the same depth and limit as the tree.
- `--color auto|always|never` (respects `NO_COLOR`), `--bar-width`, `--threads`.
- CI (fmt, clippy, MSRV 1.88, tests on Linux/Windows/macOS) and a release workflow that builds
  binaries for five targets with SHA-256 checksums.

[Unreleased]: https://github.com/IvanowGG/rdu/compare/v1.1.1...HEAD
[1.1.1]: https://github.com/IvanowGG/rdu/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/IvanowGG/rdu/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/IvanowGG/rdu/releases/tag/v1.0.0
