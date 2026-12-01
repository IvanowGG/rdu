<div align="center">

# 📦 rdu

**A parallel `du` replacement that shows the biggest folders and files as a sorted tree with size bars.**

[![CI](https://github.com/IvanowGG/rdu/actions/workflows/ci.yml/badge.svg)](https://github.com/IvanowGG/rdu/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/IvanowGG/rdu)](https://github.com/IvanowGG/rdu/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-1.88%2B-orange?logo=rust)

<img src="docs/screenshots/tree.png" alt="rdu showing a size-sorted tree of a Rust toolchain directory" width="720">

</div>

## Features

- **Parallel walk** with [rayon](https://github.com/rayon-rs/rayon): independent subtrees are measured on all cores (66,000 files / 1.3 GiB in about 0.8 s on a laptop SSD)
- **Sorted tree view** with depth limit, size bars, percentages and per-directory entry limits; small or surplus entries are folded into a single "… N more entries" row
- **`--top N`** lists the largest files anywhere below the path; `--files-only` shows just that list
- **`--exclude` globs** matched against names and relative paths (`-e target -e '*.log' -e 'src/generated'`), plus `--no-hidden`
- **`--by-ext`** breakdown of total size and file count per extension
- **`--sort size|name|files`** to order each directory
- **`--min-size`** with human input (`500K`, `1.5M`, `2GiB`)
- **`--json`** output (pruned to the same depth/limit) for scripts
- Human-readable binary sizes, colors that respect `NO_COLOR` and `--color auto|always|never`
- Never follows symlinks (no cycles, no double counting) and counts hard-linked files once on Unix; unreadable entries are counted and reported instead of aborting
- Single static binary for Windows, Linux and macOS

## Quick start

```bash
cargo install --git https://github.com/IvanowGG/rdu
rdu ~/projects -d 2
rdu . --files-only --top 10
```

## Installation

**Release binary** — download the archive for your platform from the
[releases page](https://github.com/IvanowGG/rdu/releases) (`x86_64-unknown-linux-gnu`,
`x86_64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`,
`x86_64-pc-windows-msvc`), extract it and put `rdu` on your `PATH`:

```bash
curl -LO https://github.com/IvanowGG/rdu/releases/download/v1.1.1/rdu-v1.1.1-x86_64-unknown-linux-musl.tar.gz
tar xzf rdu-v1.1.1-x86_64-unknown-linux-musl.tar.gz
sudo mv rdu-v1.1.1-x86_64-unknown-linux-musl/rdu /usr/local/bin/
```

**With cargo** (Rust 1.88+):

```bash
cargo install --git https://github.com/IvanowGG/rdu
```

**From source**:

```bash
git clone https://github.com/IvanowGG/rdu.git
cd rdu
cargo build --release      # binary in target/release/rdu
```

## Usage

```console
$ rdu .rustup/toolchains -d 2 -n 4
  1.3 GiB 100.0% ████████████████████  .rustup/toolchains
  1.3 GiB 100.0% ████████████████████  └── stable-x86_64-pc-windows-msvc/
  722 MiB  53.9% ██████████▊               ├── share/
  342 MiB  25.5% █████                     ├── bin/
  271 MiB  20.2% ████                      ├── lib/
  5.3 MiB   0.4% ▏                         ├── libexec/
 37.4 KiB   0.0% ▏                         └── … 1 more entry

1.3 GiB in 66,074 files, scanned in 759 ms
```

Largest files only:

```console
$ rdu .cargo/registry --files-only --top 5
Largest 5 files:
1.  12.6 MiB   1.8%  src/index.crates.io-1949cf8c6b5b557f/windows_i686_gnu-0.52.6/lib/libwindows.0.52.0.a
2.  12.1 MiB   1.7%  src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_gnu-0.52.6/lib/libwindows.0.52.0.a
3.   9.3 MiB   1.3%  cache/index.crates.io-1949cf8c6b5b557f/aws-lc-sys-0.47.0.crate
4.   8.9 MiB   1.3%  cache/index.crates.io-1949cf8c6b5b557f/windows-0.62.2.crate
5.   5.3 MiB   0.8%  src/index.crates.io-1949cf8c6b5b557f/windows_i686_msvc-0.52.6/lib/windows.0.52.0.lib

699 MiB in 29,093 files, scanned in 463 ms
```

JSON for scripts:

```console
$ rdu rdu --json -d 1 -n 3 -e target -e .git --top 2
{
  "root": "rdu",
  "size": 306868,
  "size_human": "300 KiB",
  "files": 18,
  "errors": 0,
  "excluded": 2,
  "hardlinks": 0,
  "tree": {
    "name": "rdu",
    "kind": "dir",
    "size": 306868,
    "files": 18,
    "children": [
      { "name": "docs", "kind": "dir", "size": 251282, "files": 3 },
      ...
    ]
  },
  "top": [
    { "path": "docs/screenshots/top.png", "size": 102835 },
    ...
  ]
}
```

Size per file type:

```console
$ rdu .cargo/registry -d 1 -n 3 --by-ext 5
  699 MiB 100.0% ████████████████████  .cargo/registry
  581 MiB  83.2% ████████████████▋     ├── src/
 84.2 MiB  12.1% ██▍                   ├── cache/
 33.0 MiB   4.7% ▉                     ├── index/
    177 B   0.0% ▏                     └── … 1 more entry

Size by file type:
  429 MiB  61.3% ████████████▎         .rs     19,365 files
 84.2 MiB  12.1% ██▍                   .crate  530 files
 36.9 MiB   5.3% █                     (none)  2,047 files
 36.0 MiB   5.2% █                     .a      6 files
 30.7 MiB   4.4% ▉                     .s      1,026 files

699 MiB in 29,093 files, scanned in 419 ms
```

More examples:

```bash
rdu ~ -d 1                         # what is eating my home directory?
rdu . -e node_modules -e .git      # skip the usual suspects
rdu /var/log -m 10M                # hide anything under 10 MiB
rdu . --bar-width 0 --color never  # plain output for logs
rdu . -j 2                         # limit worker threads
```

## Options

| Option | Default | Description |
| --- | --- | --- |
| `PATH` | `.` | Directory (or single file) to analyse |
| `-d, --depth <N>` | `3` | Levels below `PATH` to show |
| `-n, --limit <N>` | `10` | Entries shown per directory, the rest are folded |
| `-t, --top <N>` | off | Also list the N largest files |
| `--files-only` | off | Only the largest-files list (`--top 20` unless given) |
| `-e, --exclude <GLOB>` | none | Skip matching names or relative paths (repeatable) |
| `-H, --no-hidden` | off | Skip dot-files and dot-directories |
| `-m, --min-size <SIZE>` | `0` | Fold entries smaller than `SIZE` (`500K`, `1.5M`, `2GiB`) |
| `--bar-width <N>` | `20` | Bar width in cells, `0` hides bars |
| `--color <WHEN>` | `auto` | `auto` (TTY and no `NO_COLOR`), `always`, `never` |
| `-s, --sort <KEY>` | `size` | Order inside each directory: `size`, `name` or `files` |
| `-x, --by-ext [N]` | off | Also show size per file extension (top N, default 10) |
| `--json` | off | Machine-readable output |
| `-j, --threads <N>` | CPUs | Worker threads |

Sizes are apparent sizes (file length), shown in binary units (1 KiB = 1024 B). Exit codes: `0`
success, `1` if the path does not exist or an `--exclude` glob is invalid, `2` for command-line
usage errors (unknown flag, unparsable size). The JSON example above is abbreviated with `...`.

## Screenshots

| Largest files | Excludes and min-size |
| --- | --- |
| ![top files](docs/screenshots/top.png) | ![exclude](docs/screenshots/exclude.png) |
| **Size by file type** | |
| ![by extension](docs/screenshots/by-ext.png) | |

## Project structure

```
src/
  main.rs     entry point, exit codes
  cli.rs      clap argument definitions and the run() pipeline
  scan.rs     parallel directory walk (rayon), exclude globs, largest-file search
  render.rs   tree, bars, top-N list, JSON report and pruning
  size.rs     human-readable size formatting/parsing
tests/
  cli.rs      end-to-end tests running the binary on temporary directory trees
```

## Development

```bash
cargo test                              # unit + integration tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run --release -- . -e target
```

## Roadmap

- [ ] Disk usage (allocated blocks) in addition to apparent size
- [ ] `--one-file-system` to stay on one mount
- [ ] Interactive TUI mode for drilling down and deleting
- [ ] Publish to crates.io

## License

[MIT](LICENSE) © Ivailo Ivanov
