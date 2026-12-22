# Development

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release
```

## Quality gates

CI fails when code crosses these thresholds:

- Complexity: clippy's `excessive_nesting`, `cognitive_complexity`, `too_many_lines` and `too_many_arguments`, enabled in the workspace `Cargo.toml` with limits in `clippy.toml`.
  A nesting of 4 counts every block, so `impl { fn { for { if } } }` is the deepest a method may go.
- Coupling: `make coupling` runs [cargo-coupling](https://crates.io/crates/cargo-coupling) per crate and fails on any circular module dependency or a health grade below C.
  Install it with `cargo install --locked cargo-coupling`; settings live in `.coupling.toml`.
- Dependencies: `make audit` runs [cargo-audit](https://crates.io/crates/cargo-audit), which checks `Cargo.lock` against the [RustSec advisory database](https://rustsec.org).
  A known vulnerability fails the build; unmaintained and unsound crates are only reported.
  Install it with `cargo install --locked cargo-audit`.
- Quality: `.github/workflows/quality.yml` measures line coverage with `make coverage-lcov` (workspace tests plus the FTP, SFTP, WebDAV and S3 contract tests against Docker servers), uploads it to Codecov and SonarCloud, and publishes the test and coverage badge data to the `badges` branch.
  SonarCloud runs only when the `SONAR_TOKEN` secret is set, and needs Automatic Analysis switched off in the SonarCloud project.
  `.github/workflows/codeql.yml` runs CodeQL on the Rust sources.

Fix a finding by splitting the code, not by raising a threshold or adding `#[allow]`.

The oracle test (`crates/fx-core/tests/oracle.rs`) checks that the native backend returns the same results as the std backend.
The copy tests (`crates/fx-core/tests/copy.rs`) copy and move temp trees of many small files through every schedule and host method and compare the result with the source.

## Mutation testing

`make mutants` runs [cargo-mutants](https://mutants.rs): it changes the code in small ways and reports every change that no test catches.
Install it with `cargo install --locked cargo-mutants`.

A full run is slow, so narrow it with `ARGS`:

```
make mutants ARGS="-p fx-core"
make mutants ARGS="-f crates/fx-core/src/copy/plan.rs"
```

Results land in `mutants.out/`.
On Linux and macOS the target skips the backend files of other operating systems.
Platform-specific functions inside shared files are still mutated and always survive.
Not every survivor needs a test: leave equivalent mutants, tuning constants and log output.
It is a manual tool and not part of CI, also not with `--in-diff` on pull requests.
Survivors that are equivalent or belong to another platform would fail such a check although nothing is wrong, and a check that is allowed to fail gets ignored.
Run it locally on the files a change touches when that change affects copying, moving or deleting.

## Build artifacts

`make prune` removes build artifacts in `target/` that were not used for `PRUNE_DAYS` days (default 7), using [cargo-sweep](https://crates.io/crates/cargo-sweep).
The host build, test and lint targets run it afterwards and skip it with a hint when cargo-sweep is missing.
`make coverage` deletes `target/llvm-cov-target`, which otherwise grows by gigabytes.
Install it with `cargo install --locked cargo-sweep`.

## Copy benchmarks

```
python3 bench/copy/gen.py /data/datasets --scale 0.1   # D1-D6 of issue #15, fixed seed
cargo build --release -p fx-cli
bench/copy/run.sh /data/datasets /mnt/target D2 D3     # hyperfine: fx vs cp -a, xcp, fcp, rsync
```

Run `run.sh` as root for cold-cache numbers; results land in `bench/copy/results/`.

## Search benchmarks

Targets from issue #7, measured with release builds:

| Target | Goal |
|--------|------|
| Time to first result | under 50 ms on a warm SSD |
| Full walk of a 1M-file tree | within 15% of `fx walk --quiet` on the same tree (warm SSD) |
| Cancel latency | under 20 ms from cancel to the last worker stopping |

```
cargo build --release -p fx-cli
target/release/fx walk TREE --quiet
target/release/fx find TREE 'zzzqqq' --quiet     # no matches: pure matching overhead
target/release/fx find TREE '*.rs' --quiet       # many matches: adds one path allocation per match
cargo run --release -p fx-search --example search_cancel -- TREE 50
```

Numbers below are the median of 9 runs after one warm-up run, on a Ryzen 7 5800X3D (16 threads), Linux 6.18 under WSL2, ext4 on a virtual disk.
Storage detection reports `unknown` there, so the walk uses the SSD strategy (one thread per core).
All runs are warm cache; cold cache, HDD and network were not measured.

Synthetic tree: 1,000,000 empty files in 5,050 folders (200 files per folder; every 7th file ends in `.rs`, the rest in `.txt`).

| Run | Matches | Total | vs `walk --quiet` |
|-----|---------|-------|-------------------|
| `fx walk --quiet` | - | 35.9 ms | baseline |
| `fx find zzzqqq --quiet` | 0 | 37.3 ms | +4% |
| `fx find '*.rs' --quiet` | 145,000 | 52.1 ms | +45% |
| `fx find file1 --quiet` | 500,000 | 65.2 ms | +82% |

- Time to first result is 1.7 ms on the synthetic tree (occasionally about 4.4 ms).
  On `/usr` (241k files, 36k folders, a 25-match query) it is 12 to 21 ms.
- Cancel latency, from setting the flag to `search` returning with every worker stopped, over 50 runs: median 0.31 ms and worst 0.81 ms on the synthetic tree; median 0.44 ms and worst 6.1 ms on `/usr`.
- Real trees, full walk: `/usr` takes about 300 ms for both `walk --quiet` and a non-matching `find`; `~/.cargo/registry` (50k files) takes about 14 ms for `walk --quiet` and 15 ms for a non-matching `find`.

Status against the targets:

- First result: met on a warm SSD-like disk.
- Cancel: met.
- Full walk within 15%: met when few entries match (+4%), missed when many do (+45% at 14.5% of entries matching, +82% at 50%).
  A match costs one `PathBuf` allocation and a batch vector, and `walk` allocates paths for folders only.
  Realistic queries match a small share of entries, but the target is not met for match-heavy queries.
- Not measured: the Linux kernel checkout, cold cache, HDD and network.

The timings above were taken before hit paths became a single allocation, so they need to be measured again on an idle machine.

Laying out the result list takes a median of 0.32 ms per frame with 100,000 hits (release build, headless, without painting on a GPU); the goal is under 16 ms.
`cargo test --release -p fx-gui -- --ignored search_results_frame_time --nocapture` prints it.
Frame times of a real window while results stream in were not measured.

### Engines

Compare engines on the same tree and query with the console app; the summary line names the engine that answered and the time to the first result and in total.

```
cargo build --release -p fx-cli
target/release/fx engines TREE                          # which engines can serve TREE
target/release/fx find TREE 'zzzqqq' --engine walk --quiet
target/release/fx find TREE 'zzzqqq' --engine plocate --quiet     # Linux, plocate installed and its database built
target/release/fx find TREE 'zzzqqq' --engine spotlight --quiet   # macOS
target/release/fx find TREE 'zzzqqq' --engine everything --quiet  # Windows, Everything running
target/release/fx find TREE 'zzzqqq' --engine windows_search --quiet
```

An engine that cannot serve the folder is replaced by the walk and the summary says so, so check that the engine named at the end of the line is the one you meant to measure.
Use the same query for every engine and take the median of several runs after a warm-up, as above.
For an index, also note the age it reports, because a stale index is fast and incomplete.

Measured on 2026-12-11 with a release build, median of 9 runs after one warm-up run, warm cache, on a Ryzen 7 5800X3D (16 threads), Linux 6.18 under WSL2, ext4 on a virtual disk.
Storage detection reports `unknown`, so the walk uses 16 stat and 16 walk threads.
Tree: `/usr` with 241,063 files, 35,928 folders and one unreadable folder.

| Engine | Query | Matches | Time to first result | Total |
|--------|-------|---------|----------------------|-------|
| `walk` (`fx walk --quiet`, for reference) | - | - | - | 372 ms |
| `walk` | `zzzqqq` | 0 | - | 400 ms |
| `walk` | `*.so` | 2,473 | 7.1 ms | 421 ms |
| `walk` | `lib` | 5,980 | 6.6 ms | 430 ms |
| `plocate` | | | not measured yet | not measured yet |
| `spotlight` | | | not measured yet | not measured yet |
| `everything` | | | not measured yet | not measured yet |
| `windows_search` | | | not measured yet | not measured yet |

The `find` totals include opening the engine registry and the process start, which is why they sit above `fx walk --quiet`.
plocate is not installed on this machine, and there is no macOS or Windows host here.
To fill in the other rows, run the commands above on a machine that has the index, with the folder indexed and the index up to date.

## Builds and releases

Linux and Windows artifacts are built in Docker (`docker/Dockerfile`), so they need no local toolchain:

```
make test-container   # fmt, clippy -D warnings, tests, inside the Linux image
make e2e              # launch fx-gui under Xvfb, screenshot to dist/e2e/screenshot.png
make build-linux      # dist/linux/{fx,fx-gui}
make build-windows    # dist/windows/{fx.exe,fx-gui.exe}
make build-osx        # native, on a Mac only: dist/macos/
```

## Build info

The About dialog (toolbar button or `F1`) shows the version, build hash, build date and author.
`crates/fx-gui/build.rs` resolves the hash from the env var `FX_GIT_HASH`, then `git rev-parse --short=12 HEAD`, then `unknown`.
Local builds append `-dirty` when the tree has uncommitted changes.
The date comes from `FX_BUILD_DATE`, then `SOURCE_DATE_EPOCH`, then the current UTC date.
Without `.git` (for example in Docker, where `.dockerignore` excludes it) the hash is `unknown` unless `FX_GIT_HASH` is set.
`release.yml` computes both values once in the `meta` job and passes them to all platform builds, as `--build-arg` for Docker and as env vars for macOS.
To override locally: `FX_GIT_HASH=abc123 FX_BUILD_DATE=2026-01-01 cargo build -p fx-gui`.

## Releases

Bump `version` in the workspace `Cargo.toml`, commit, then tag `vX.Y.Z`.
`.github/workflows/release.yml` refuses a tag that does not match the version and publishes Linux (tar.gz, .deb, AppImage), Windows (zip, MSI) and macOS (dmg, unsigned) assets.

## Documentation screenshots

`make screenshots` retakes the pictures of [Features](features.md) into `docs/images/features/`.
It builds the release GUI in Docker and drives it with `xdotool` under Xvfb, in a container whose home folder and drives are made up, so nothing from your machine appears.
`docker buildx build --build-arg SECTIONS="bulk_rename settings" …` retakes only those sections of `capture.sh`.
`scripts/screenshots/capture.sh` clicks at fixed coordinates, so check the pictures after a layout change.

