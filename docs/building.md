# Building

## Requirements

| Tool | Version | Why |
| --- | --- | --- |
| Rust | 1.75+ (2021 edition) | engine, CLI, Tauri backend |
| Node.js | 20+ | Vite + SolidJS frontend |
| Tauri system libs | see below | webview, tray, bundle |
| `pkg-config`, `libssl-dev` | any | `reqwest` (rustls is used, but pkg-config is needed) |

Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

Fedora:

```bash
sudo dnf install gcc gcc-c++ make webkit2gtk4.1-devel gtk3-devel \
  libappindicator-gtk3-devel librsvg2-devel patchelf
```

Arch:

```bash
sudo pacman -S base-devel webkit2gtk-4.1 gtk3 libappindicator-gtk3 librsvg patchelf
```

## Common commands

```bash
make install-deps     # distro-aware dependency install
make dev              # vite + tauri dev (hot reload)
make build            # release binary + bundles (deb, rpm, AppImage)
make test             # cargo test + tsc
make lint             # rustfmt --check + clippy -D warnings + eslint-free TS check
make cli              # just the `tuxforge` binary, no webview
make run-cli ARGS="scan --format json"
```

Without Node or a webview you can still build and use the CLI/TUI:

```bash
cargo build --release -p tuxforge-cli
./target/release/tuxforge --tui
```

## Packaging

Tauri produces `deb`, `rpm` and `AppImage` bundles in
`target/release/bundle/`. `packaging/` contains the systemd-independent extras:

- `tuxforge.desktop` — desktop entry (categories `System`, `Settings`)
- `io.github.tuxforge.app.metainfo.xml` — AppStream metadata, so the app appears in
  GNOME Software / KDE Discover with a description and screenshots
- `tuxforge.sudoers` — optional, allows password-less apply for a specific user

### Cross-compilation

The engine is pure Rust and cross-compiles cleanly (`cargo zigbuild`). The GUI
cannot: WebKitGTK bindings are per-architecture. Build the GUI natively, or use the
`tauri-action` workflow which builds on each target.

## Testing

```bash
cargo test                                    # unit tests, no root, temp dirs only
cargo test --test distro_matrix               # every supported distribution fixture
cargo test -p tuxforge-cli                    # CLI integration tests
TUXFORGE_ROOT=$(mktemp -d) cargo run -p tuxforge-cli -- scan --dry-run
```

Tests never touch the host: `SystemContext` is built over a temporary root and the
executor is a mock. A test that needs root is a bug.

## Debugging

```bash
TUXFORGE_LOG=tuxforge=debug cargo run -p tuxforge-cli -- scan
sudo tail -f /var/log/tuxforge.log
```

In the GUI, the Settings page streams the same log file.
