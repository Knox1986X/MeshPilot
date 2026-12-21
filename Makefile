# TuxForge — developer entry points.
#
# `make` with no target prints the help. Everything here is a thin wrapper around
# cargo/npm so CI and a human run exactly the same commands.

SHELL := /bin/bash
CARGO ?= cargo
NPM ?= npm
ARGS ?=
BIN := target/release/tuxforge

.DEFAULT_GOAL := help
.PHONY: help install-deps dev build cli run-cli test test-rust test-web lint fmt check \
        dist clean package install uninstall docs

help: ## Show this help
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

install-deps: ## Install build dependencies for the detected distribution
	@if command -v apt-get >/dev/null; then \
		sudo apt-get update && sudo apt-get install -y build-essential pkg-config \
		libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf; \
	elif command -v dnf >/dev/null; then \
		sudo dnf install -y gcc gcc-c++ make webkit2gtk4.1-devel gtk3-devel \
		libappindicator-gtk3-devel librsvg2-devel patchelf; \
	elif command -v pacman >/dev/null; then \
		sudo pacman -S --needed base-devel webkit2gtk-4.1 gtk3 libappindicator-gtk3 librsvg patchelf; \
	elif command -v zypper >/dev/null; then \
		sudo zypper install -y gcc gcc-c++ make webkit2gtk3-devel gtk3-devel libappindicator3-1 librsvg-devel patchelf; \
	else echo "unknown package manager — install the Tauri dependencies manually (docs/building.md)"; exit 1; fi
	@command -v node >/dev/null || echo "Node.js 20+ is required for the frontend"

dev: ## Run the desktop app with hot reload
	$(NPM) install
	$(NPM) run tauri dev

build: ## Release build with bundles (deb, rpm, AppImage)
	$(NPM) install
	$(NPM) run tauri build

cli: ## Build only the `tuxforge` CLI/TUI binary
	$(CARGO) build --release -p tuxforge-cli
	@echo "built $(BIN)"

run-cli: cli ## Run the CLI: make run-cli ARGS="scan --dry-run"
	$(BIN) $(ARGS)

test: test-rust test-web ## Run every test

test-rust: ## cargo test (engine + CLI), no root required
	$(CARGO) test --workspace --all-targets

test-web: ## TypeScript type check + frontend build
	$(NPM) install --no-audit --no-fund
	$(NPM) run typecheck
	$(NPM) run build

lint: ## rustfmt --check, clippy -D warnings, tsc
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(NPM) run typecheck

fmt: ## Format Rust and the frontend
	$(CARGO) fmt --all

check: lint test ## Lint + test, what CI runs

package: build ## Copy the built bundles into ./artifacts
	mkdir -p artifacts
	cp -v target/release/bundle/deb/*.deb artifacts/ 2>/dev/null || true
	cp -v target/release/bundle/rpm/*.rpm artifacts/ 2>/dev/null || true
	cp -v target/release/bundle/appimage/*.AppImage artifacts/ 2>/dev/null || true
	cp -v $(BIN) artifacts/ 2>/dev/null || true

install: cli ## Install the CLI to /usr/local/bin (GUI: use the .deb/.rpm)
	sudo install -Dm755 $(BIN) /usr/local/bin/tuxforge
	sudo install -Dm644 packaging/tuxforge.desktop /usr/share/applications/tuxforge.desktop
	sudo install -Dm644 src/public/logo.svg /usr/share/icons/hicolor/scalable/apps/io.github.tuxforge.app.svg
	sudo install -Dm644 packaging/io.github.tuxforge.app.metainfo.xml \
		/usr/share/metainfo/io.github.tuxforge.app.metainfo.xml
	@echo "installed. run: tuxforge scan"

uninstall: ## Remove the installed CLI and desktop files
	sudo rm -f /usr/local/bin/tuxforge \
		/usr/share/applications/tuxforge.desktop \
		/usr/share/icons/hicolor/scalable/apps/io.github.tuxforge.app.svg \
		/usr/share/metainfo/io.github.tuxforge.app.metainfo.xml

clean: ## Remove build artefacts (keeps node_modules)
	$(CARGO) clean
	rm -rf dist artifacts src-tauri/gen

dist: ## Source tarball for a release
	@version=$$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2); \
	name=tuxforge-$$version; \
	git archive --prefix=$$name/ -o $$name.tar.gz HEAD; \
	echo "wrote $$name.tar.gz"
