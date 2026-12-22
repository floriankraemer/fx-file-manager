CARGO  ?= cargo
ARGS   ?=
DOCKER ?= docker
# Mutants in code this host does not compile always survive, so leave those files out.
HOST := $(shell uname -s)
MUTANTS_SKIP_Linux := macos.rs windows.rs windows_copy.rs std_copy.rs
MUTANTS_SKIP_Darwin := linux.rs windows.rs windows_copy.rs std_copy.rs
MUTANTS_EXCLUDE = $(foreach file,$(MUTANTS_SKIP_$(HOST)),--exclude '**/sys/$(file)')
ifeq ($(HOST),Linux)
MUTANTS_EXCLUDE += --exclude '**/meta/macos*.rs'
endif
# Test modules, and the io_uring backend that only the `uring` feature compiles.
MUTANTS_EXCLUDE += --exclude '**/*tests.rs' --exclude-re 'uring_copy'
DOCKERFILE := docker/Dockerfile
LINUX_IMAGE := fx-linux-builder

# Named volumes so the crate registry and the sccache store survive `--rm`.
# Both mountpoints belong to the image's cache group (gid 2000), which DOCKER_USER joins.
DOCKER_MOUNTS = -v "$(CURDIR)":/workspace -w /workspace \
	-v fx-cargo-registry:/usr/local/cargo/registry \
	-v fx-sccache:/sccache

# Run as the developer who owns the checkout, not root: `/workspace` is a bind
# mount, and a root container would leave `target/` owned by root on the host.
# HOME is redirected because the image's /root is not writable by this uid.
DOCKER_USER = --user $(shell id -u):$(shell id -g) --group-add 2000 -e HOME=/tmp
# Build artifacts older than this many days are removed by `make prune`.
PRUNE_DAYS ?= 7
COVERAGE_IGNORE := fx-gui/|icon-theme/src/lib.rs
COUPLING_CRATES := fx-core fx-search fx-remote fx-thumbs fx-app fx-gui fx-cli icon-theme

RUN_LINUX = $(DOCKER) run --rm --init $(DOCKER_USER) $(DOCKER_MOUNTS) $(LINUX_IMAGE)

.PHONY: help all debug build build-linux build-windows build-osx release gui cli test lint coupling audit fmt check coverage coverage-lcov mutants \
	linux-image test-container test-remote e2e screenshots clean prune

.DEFAULT_GOAL := help

##@ General

## Show this help
help:
	@awk 'BEGIN { c_head = "\033[1;33m"; c_tgt = "\033[36m"; c_off = "\033[0m" } \
		/^##@/ { printf "\n%s%s%s\n", c_head, substr($$0, 5), c_off; next } \
		/^## / { desc = substr($$0, 4); next } \
		/^[a-zA-Z_-]+:/ { if (desc != "") printf "  %s%-18s%s %s\n", c_tgt, substr($$0, 1, index($$0, ":") - 1), c_off, desc; desc = "" }' \
		$(MAKEFILE_LIST)
	@echo

all: build

##@ Development

## Debug build of the whole workspace
debug:
	$(CARGO) build --workspace
	@$(MAKE) --no-print-directory prune

## Optimized build of the whole workspace
release:
	$(CARGO) build --workspace --release
	@$(MAKE) --no-print-directory prune

## Build and start the egui explorer: make gui ARGS=/usr
gui:
	$(CARGO) run --release -p fx-gui -- $(ARGS)
	@$(MAKE) --no-print-directory prune

## Build and run the console lister: make cli ARGS="walk /usr --quiet"
cli:
	$(CARGO) run --release -p fx-cli -- $(ARGS)
	@$(MAKE) --no-print-directory prune

##@ Quality

## Run all tests on the host
test:
	$(CARGO) test --workspace
	@$(MAKE) --no-print-directory prune

## Line coverage (needs cargo-llvm-cov); egui rendering in fx-gui is excluded, target 85%
coverage:
	$(CARGO) llvm-cov --workspace --summary-only --fail-under-lines 85 \
		--ignore-filename-regex '$(COVERAGE_IGNORE)'
	rm -rf target/llvm-cov-target

## lcov.info for CI uploads, without the threshold; also counts the server contract tests (needs Docker)
coverage-lcov:
	$(CARGO) llvm-cov clean --workspace
	$(CARGO) llvm-cov --no-report --workspace
# The log stays out of the output so the test badge does not count these tests twice.
	FX_TEST_CARGO="$(CARGO) llvm-cov --no-report" ./docker/remote/test.sh > target/contract-tests.log 2>&1 \
		|| { cat target/contract-tests.log; exit 1; }
	$(CARGO) llvm-cov report --lcov --output-path lcov.info \
		--ignore-filename-regex '$(COVERAGE_IGNORE)'
	rm -rf target/llvm-cov-target

## Mutation tests (needs cargo-mutants), slow: make mutants ARGS="-p fx-core"
mutants:
	$(CARGO) mutants $(MUTANTS_EXCLUDE) $(ARGS)

## Clippy with warnings as errors
lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	@$(MAKE) --no-print-directory prune

## Coupling gate (needs cargo-coupling): no module cycles, health grade C or better per crate
coupling:
	@for crate in $(COUPLING_CRATES); do \
		echo "== $$crate"; \
		$(CARGO) coupling --check --no-git --max-critical=0 --max-circular=0 --min-grade=C crates/$$crate/src || exit 1; \
	done

## Known vulnerabilities in Cargo.lock (needs cargo-audit and network access)
audit:
	$(CARGO) audit

## Format all crates
fmt:
	$(CARGO) fmt --all

## Everything CI checks (host)
check:
	$(CARGO) fmt --all --check
	$(MAKE) lint test coupling audit

## fmt, clippy and tests inside the Linux image
test-container: linux-image
	$(RUN_LINUX) sh -c 'cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && xvfb-run -a cargo test --workspace'

## fx-remote contract tests against SFTP, FTP, WebDAV and S3 servers in Docker
test-remote:
	./docker/remote/test.sh

##@ Containers

## Build the Linux builder image (toolchain, GUI libs, Xvfb)
linux-image:
	$(DOCKER) build --target linux-builder -t $(LINUX_IMAGE) -f $(DOCKERFILE) .

## Launch the release GUI under Xvfb; screenshot to dist/e2e/
e2e: linux-image
	$(RUN_LINUX) sh -c 'cargo build --release -p fx-gui && scripts/e2e-smoke.sh target/release/fx-gui /usr dist/e2e/screenshot.png'

## Retake the documentation pictures in docs/images/features/
screenshots:
	rm -rf docs/images/features
	$(DOCKER) buildx build --target screenshots -f $(DOCKERFILE) --output type=local,dest=docs/images/features .

##@ Release builds

## Linux and Windows artifacts (macOS needs a Mac: see build-osx)
build: build-linux build-windows

## Export dist/linux/ (fx-gui, fx) built in Docker
build-linux:
	$(DOCKER) buildx build --target linux-artifact -f $(DOCKERFILE) --output type=local,dest=dist/ .

## Export dist/windows/ (fx-gui.exe, fx.exe) cross-built with mingw-w64
build-windows:
	$(DOCKER) buildx build --target windows-artifact -f $(DOCKERFILE) --output type=local,dest=dist/ .

## Native macOS build into dist/macos/ (Mac host only, no container)
build-osx:
	@if [ "$$(uname -s)" != Darwin ]; then echo "build-osx needs a macOS host (Apple SDK cannot run in a Linux container)" >&2; exit 1; fi
	$(CARGO) build --release --workspace
	mkdir -p dist/macos
	cp target/release/fx-gui target/release/fx dist/macos/
	@$(MAKE) --no-print-directory prune

##@ Maintenance

## Remove build artifacts unused for PRUNE_DAYS days (needs cargo-sweep, skipped without it)
prune:
	@if $(CARGO) sweep --version >/dev/null 2>&1; then \
		$(CARGO) sweep --time $(PRUNE_DAYS); \
	else \
		echo "prune skipped: cargo install --locked cargo-sweep"; \
	fi

## cargo clean and remove dist/
clean:
	$(CARGO) clean
	rm -rf dist
