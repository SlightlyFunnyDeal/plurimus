## What and why

<!-- What changes for someone using plurimus, and why. The title and this text
become the squash commit. -->

## Changelog

<!-- The CHANGELOG.md entry this adds under [Unreleased], or "None" if users
won't notice the change. -->

## Breaking changes

<!-- "None", or each break and how a user migrates. Mark the title with `!`. -->

## Checks

- [ ] The CONTRIBUTING.md check list passes locally
- [ ] New behaviour has a test that fails without the change
- [ ] GPU tests run (`cargo test --all-features -- --ignored`), if the 3d stack changed
