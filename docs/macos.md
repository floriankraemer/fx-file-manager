# macOS: tested, but no downloads and no support

**This project does not release or support fx on macOS.
The maintainer will not pay for it: no Apple Developer account, no Mac hardware.**

If you want fx on macOS, build it yourself, on your own Mac.
If you want it signed or notarized, do that with your own Apple Developer account, at your own cost.

## What this means

- `.github/workflows/macos.yml` runs clippy and the tests on GitHub's free macOS runner after each push to `master` that touches code.
  Pull requests run it only when they change that workflow.
- GitHub cancels the job when no macOS runner is free within 15 minutes, so a cancelled run says nothing about the code.
- Releases, including the rolling `latest` build, contain no macOS assets.
- The macOS code may be broken at any time, and nobody checks the app by hand.
- A macOS failure never blocks a change or a release.

## Building it yourself

You need a Mac with Rust and the Xcode command line tools.

```
cargo test --workspace   # test
make build-osx           # build into dist/macos/
```

`make build-osx` produces the plain `fx` and `fx-gui` binaries.
For an app bundle, start from `assets/macos/Info.plist`.
Signing, notarizing and packaging are up to you.

## Decision record

- Status: accepted, 2026-12-29; amended 2026-12-30.
- Context: macOS needs Apple hardware or macOS CI runners to build and test, and a paid Apple Developer account to ship an app that Gatekeeper accepts.
  Failures on macOS kept getting in the way of work on the other platforms.
- Decision: remove every macOS job from CI and from the release pipeline.
- Amendment: the tests run again, in a workflow of their own.
  The slow runs were jobs that waited for a runner, not slow builds, so they only hurt because other jobs waited for them.
- Consequences: no macOS downloads and no guarantee that the macOS code works.
  People who want macOS carry the effort and the cost themselves.
