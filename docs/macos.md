# macOS: no builds, no tests, no support

**This project does not build, test, release or support fx on macOS.
The maintainer will not pay for it: no Apple Developer account, no Mac hardware, no macOS CI.**

If you want fx on macOS, build and test it yourself, on your own Mac.
If you want it signed or notarized, do that with your own Apple Developer account, at your own cost.

## What this means

- CI runs on Linux and Windows only.
- Releases, including the rolling `latest` build, contain no macOS assets.
- The macOS code stays in the source tree, but nothing verifies it.
  It may fail to compile or misbehave at any time.
- Mentions of macOS elsewhere in this documentation describe what that code is meant to do, not tested behavior.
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

- Status: accepted, 2026-12-29.
- Context: macOS needs Apple hardware or macOS CI runners to build and test, and a paid Apple Developer account to ship an app that Gatekeeper accepts.
  Failures on macOS kept getting in the way of work on the other platforms.
- Decision: remove every macOS job from CI and from the release pipeline.
- Consequences: no macOS downloads and no guarantee that the macOS code works.
  People who want macOS carry the effort and the cost themselves.
