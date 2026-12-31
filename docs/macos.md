# macOS: unsigned builds

Releases contain a disk image for Apple Silicon, `fx-vX.Y.Z-macos-arm64.dmg`.
**It is not signed or notarized, and nobody checks the app by hand**: the project has no Apple Developer account and no Mac hardware.

Gatekeeper refuses to open an unsigned app that was downloaded.
Copy `fx.app` to Applications, then remove the download mark once:

```
xattr -cr /Applications/fx.app
```

The disk image contains the app only, not the `fx` console tool.

## What this means

- `.github/workflows/macos.yml` runs clippy and the tests on GitHub's free macOS runner after each push to `master` that touches code.
  Pull requests run it only when they change that workflow.
- GitHub cancels the job when no macOS runner is free within 15 minutes, so a cancelled run says nothing about the code.
- `release.yml` builds the disk image in a job of its own and adds it to the draft release afterwards.
  If the job got no runner, re-run it before you publish the draft.
- The rolling `latest` build has no macOS asset.
- A macOS failure never blocks a change or the Linux and Windows assets of a release.

## Building it yourself

You need a Mac with Rust and the Xcode command line tools.

```
cargo test --workspace   # test
make build-osx           # build into dist/macos/
```

`make build-osx` produces the plain `fx` and `fx-gui` binaries.
`release.yml` shows how the app bundle and the disk image are assembled.
If you want it signed or notarized, do that with your own Apple Developer account.

## Decision record

- Status: accepted, 2026-12-29; amended 2026-12-30 and 2026-12-31.
- Context: macOS needs Apple hardware or macOS CI runners to build and test, and a paid Apple Developer account to ship an app that Gatekeeper accepts.
  Failures on macOS kept getting in the way of work on the other platforms.
- Decision: remove every macOS job from CI and from the release pipeline.
- First amendment: the tests run again, in a workflow of their own.
  The slow runs were jobs that waited for a runner, not slow builds, so they only hurt because other jobs waited for them.
- Second amendment: releases contain an unsigned disk image again, built in a job that no other asset waits for.
- Consequences: users have to get past Gatekeeper themselves, and no one guarantees that the app works.
