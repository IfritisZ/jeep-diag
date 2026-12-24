# Releasing

GitHub tests and builds; a Mac holding the signing key signs and publishes. There is no secret on GitHub.

1. Raise `version` in `Cargo.toml` and run `cargo check` so `Cargo.lock` follows.
2. In `CHANGELOG.md`, turn "Unreleased" into `## [X.Y.Z] - date`. That section becomes the GitHub release notes.
3. Commit, push to `main`, and run, with one sentence per change **in English and Spanish**:

       tools/publish.sh "First change | Primera novedad" "Second change | Segunda novedad"

It tags the version, waits for the build, signs the list of files and creates the release. It needs `gh` signed in and
a clean copy equal to `origin/main`. Do not edit the files while it runs.

## The signing key

It is in the Mac's keychain, as "Jeep Diag firma". **If it is lost, installed copies will not accept new versions** and
will have to be reinstalled by hand. Keep a backup outside that Mac. Never put it in the repository.

## Names that must stay

The project was called Jeep Diag until December 2026. Copies up to 0.16.0 check these names before updating:

- The signed list, `version.txt`, starts with `jeep-diag 1`, uses the words `nota` and `archivo`, and its signature is
  `version.txt.firma`.
- The Mac package in that list, `openOBD-mac-update.tar.gz`, holds `Jeep Diag.app` with a program called `jeep-diag`.
  It is the same app as `openOBD-mac.tar.gz`, which is the one to download by hand.

Copies up to 0.17.0 show only the Spanish notes, the `nota` lines. Newer ones pick `nota` or `note` by language.

Newer copies accept both names. An app updated in place keeps its file name.

## Building by hand

| System | Command |
|---|---|
| Mac | `tools/package-mac.sh` leaves `dist/openOBD.app` |
| Windows | `cargo build --release`, or from a Mac `cargo xwin build --release --target x86_64-pc-windows-msvc` |
| Linux | `cargo build --release` |
