<p align="center"><img src="assets/logo.png" alt="fx File Manager logo" width="320"></p>

# fx File Manager

[![CI](https://github.com/floriankraemer/fx-file-manager/actions/workflows/latest.yml/badge.svg?branch=master)](https://github.com/floriankraemer/fx-file-manager/actions/workflows/latest.yml)
[![Tests](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/floriankraemer/fx-file-manager/badges/tests.json)](https://github.com/floriankraemer/fx-file-manager/actions/workflows/quality.yml)
[![Coverage](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/floriankraemer/fx-file-manager/badges/coverage.json)](https://github.com/floriankraemer/fx-file-manager/actions/workflows/quality.yml)
[![codecov](https://codecov.io/gh/floriankraemer/fx-file-manager/graph/badge.svg)](https://codecov.io/gh/floriankraemer/fx-file-manager)
[![Quality Gate](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_fx-file-manager&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=floriankraemer_fx-file-manager)
[![Maintainability](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_fx-file-manager&metric=sqale_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_fx-file-manager)
[![Reliability](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_fx-file-manager&metric=reliability_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_fx-file-manager)
[![Security](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_fx-file-manager&metric=security_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_fx-file-manager)
[![CodeQL](https://github.com/floriankraemer/fx-file-manager/actions/workflows/codeql.yml/badge.svg?branch=master)](https://github.com/floriankraemer/fx-file-manager/actions/workflows/codeql.yml)
[![License](https://img.shields.io/github/license/floriankraemer/fx-file-manager)](LICENSE)

A performance optimized cross platform file manager written in Rust.
It searches file names recursively with results that stream in while the walk runs, and needs no index.
It renames many files at once with a rule chain, tokens from file dates, EXIF and ID3 tags, and a live preview.
It browses, extracts and creates zip and tar archives, including `.tar.gz` and `.tar.zst`.
It opens SSH/SFTP, FTP/FTPS, WebDAV, S3 and Google Drive servers as tabs, shows free space and eject buttons for devices, and copies between all of them.

<p align="center"><img src="docs/screenshot.png" alt="Screenshot of the fx File Manager"></p>

## Platforms

fx is built and released for Linux and Windows.
**macOS is not supported: there are no downloads, and the maintainer will not pay for it.**
CI only runs the tests there, without blocking anything.
If you want it, build it on your own Mac, with your own Apple Developer account: see [macOS](docs/macos.md).

## Documentation

- [Features, with screenshots](docs/features.md)
- [Archives](docs/archives.md)
- [Layout](docs/layout.md)
- [Remote servers](docs/remote.md): SFTP, FTP, WebDAV, S3 and Google Drive
- [Devices and network](docs/devices.md)
- [Settings](docs/settings.md)
- [Themes](docs/themes.md)
- [Translating](docs/translating.md)
- [Console app](docs/console.md)
- [Copy engine](docs/copy-engine.md)
- [Performance](docs/performance.md)
- [Development, builds and releases](docs/development.md)

## Contributing

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
`fix` bumps the patch version, `feat` the minor version, and `!` or `BREAKING CHANGE` a breaking release.

## License

GPL-3.0-only. See [LICENSE](LICENSE).
Copyright (c) 2026 Florian Krämer.
