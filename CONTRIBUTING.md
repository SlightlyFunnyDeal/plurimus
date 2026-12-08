# Contributing

This page lists what a change needs before it can be merged.

## Before you start

[ARCHITECTURE.md](ARCHITECTURE.md) describes what plurimus is meant to be: its
purpose, non-goals, feature tiers, and the rules every change follows. If your
change breaks one of those rules or adds public API, open an issue or a draft
pull request to discuss it before you build it. A public item has to stay
compatible until the next major release, and the file's Public API section says
how new items should be shaped.

## Setup

- Rustup installs the toolchain pinned in `rust-toolchain.toml` on your first
  build. The minimum-Rust checks also need the oldest supported toolchain:
  `rustup toolchain install 1.97.1 --target wasm32-unknown-unknown`.
- You need Git 2.30 or newer, because the repository uses SHA-256 object IDs.
- Optionally, run `git config core.hooksPath .githooks` to format staged
  markdown with [biome](https://biomejs.dev) when you commit.

## Checks

CI runs these commands with every rustc warning denied. Run them before you ask
for review:

```sh
export CARGO_BUILD_WARNINGS=deny

cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo insta test --all-features --unreferenced reject --test-runner cargo-test
RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps
cargo semver-checks --all-features --release-type minor

cargo hack check --each-feature
cargo check --no-default-features --examples
set -o pipefail; cargo tree --no-default-features --features crossterm,ui,2d,test-util -e normal --prefix none | { ! grep -E '^(bevy_render|wgpu) v'; }
set -o pipefail; cargo tree --no-default-features --features ui,2d,3d,test-util -e normal --prefix none | { ! grep -E '^crossterm v'; }
cargo publish --dry-run

cargo clippy --target wasm32-unknown-unknown --no-default-features --features web -- -D warnings
cargo clippy --example web --target wasm32-unknown-unknown --no-default-features --features web,ui -- -D warnings
cargo clippy --example ratman --example lander --target wasm32-unknown-unknown --no-default-features --features web,ui,2d,3d -- -D warnings

cargo +1.97.1 check --all-features
cargo +1.97.1 check --target wasm32-unknown-unknown --no-default-features --features web

typos
cargo deny check
cargo shear --deny-warnings
zizmor .github/workflows
```

Besides rustup, you need `cargo-hack`, `cargo-insta`, `cargo-semver-checks`,
`typos-cli`, `cargo-deny`, `cargo-shear` and [zizmor](https://docs.zizmor.sh). The two
`cargo tree` lines check that the render stack stays under `3d` and the
terminal under `crossterm`. CI also builds the docs on nightly the way docs.rs
does, and runs daily. CI has no GPU, so if you change the 3d stack, run the GPU tests
yourself with `cargo test --all-features -- --ignored`. CI also reports test
coverage without failing on it; `cargo cov` prints the same summary per file
(it needs `cargo-llvm-cov`).

The tests run whole apps headlessly through the `testing` module. A change in
behaviour needs a test that fails without it.

## Commits and pull requests

Open one pull request per change. Pull requests are squash-merged, so the title
and description become the commit message on `main`.

Write the title as a [conventional commit](https://www.conventionalcommits.org/):
`<type>(<scope>): <subject>`, where the type is one of `feat`, `fix`, `docs`,
`style`, `refactor`, `perf`, `test`, `chore`, `build` or `ci`. Mark a breaking
change with `!` after the type, and describe the migration in the body.

`main` accepts only signed commits. Sign yours with an SSH or GPG key that you
have added to your GitHub account as a signing key.

If users will notice the change, add an entry to [CHANGELOG.md](CHANGELOG.md)
under `[Unreleased]`, in [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
form, saying what the software now does differently. If your change alters an
entry that hasn't been released yet, edit that entry instead of adding one.

A pull request merges once a code owner approves it and the checks pass.

## Releasing

Releases are published from GitHub Actions, without a crates.io token:

1. Open a release pull request that sets the new version in `Cargo.toml` and
   moves the `[Unreleased]` entries under a `## [X.Y.Z] - YYYY-MM-DD` heading.
   Merge it, and wait for its CI run on `main` to pass.
2. Tag that commit with a signed tag and push it:
   `git tag -s vX.Y.Z -m "plurimus X.Y.Z"`, then `git push origin vX.Y.Z`.
3. The release workflow checks that the tag matches the version, is signed by
   the maintainer, points at a commit on `main` whose CI passed, and has a
   changelog section. It then publishes to crates.io and creates the GitHub
   release with that section as its notes.

If the push started no run, or the run failed because CI had not finished, run
the release workflow by hand from the tag ("Use workflow from" the tag).

## License

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed under the MIT and Apache-2.0 licenses, without any additional
terms or conditions.
