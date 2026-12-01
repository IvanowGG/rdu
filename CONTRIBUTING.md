# Contributing to rdu

Thanks for helping improve rdu!

## Setup

Install Rust 1.88 or newer via [rustup](https://rustup.rs), then:

```bash
git clone https://github.com/IvanowGG/rdu.git
cd rdu
cargo test
```

## Before opening a pull request

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

- Unit tests live next to the code (`#[cfg(test)]` modules); end-to-end tests in `tests/cli.rs`
  build temporary directory trees with `tempfile` and run the real binary with `assert_cmd`.
- Add an entry under `## [Unreleased]` in `CHANGELOG.md`.
- Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:` ...).

## Design notes

- `scan.rs` must stay free of output concerns; it only builds the `Node` tree.
- `render.rs` takes a finished tree and never touches the file system.
- Keep the binary dependency-light: new dependencies need a good reason.

## Reporting bugs

Please include `rdu --version`, your OS and file system, the command you ran, and what you
expected to see.
