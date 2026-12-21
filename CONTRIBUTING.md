# Contributing to TuxForge

Thanks for helping. The project has one non-negotiable rule: **a change that cannot
be rolled back does not get merged.**

## Getting set up

```bash
make install-deps
make test
make dev
```

`docs/building.md` lists the per-distribution packages.

## Where things live

| I want to… | go to |
| --- | --- |
| add an optimization | `crates/tuxforge-core/src/modules/<category>/` |
| support a distribution | `data/package_map.yaml`, `src/distro.rs` |
| teach the driver DB a device | `data/driver_database.yaml` |
| change a sysctl preset | `data/sysctl_presets.yaml` |
| add a CLI command | `crates/tuxforge-cli/src/cli.rs` + `main.rs` |
| add a GUI page | `src/src/pages/` + `src-tauri/src/commands/` |
| fix a translation | `src/src/lib/i18n.tsx`, `crates/tuxforge-core/src/i18n.rs` |

## Adding a module

1. Pick the category file. Most modules are 40 lines using a helper:

```rust
pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(PackageSetModule::new(
        ModuleMeta::new(
            "neovim",
            "Neovim",
            "Installs the editor everything else assumes you have.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain("A terminal editor is the one tool you miss on a fresh SSH session."),
        &["neovim"],
    ))]
}
```

2. Add the package key to `data/package_map.yaml` for all four bases.
3. Register it in the category's `modules()` — nothing else to wire.
4. Add a test: at minimum that `scan()` on a fixture root returns `Ok`.
5. Run `cargo test -p tuxforge-core` and `make lint`.

### Module checklist

- [ ] `scan()` is read-only and tolerates missing files/commands
- [ ] `apply()` routes every write through `ctx.write_file_for()` and every command
      through `ctx.run()`, so dry-run works
- [ ] `rollback()` restores what `apply()` changed
- [ ] the id is snake_case and unique (`registry` has a test for this)
- [ ] a risk level and an `explain()` paragraph are set
- [ ] findings carry both a current and a recommended value

## Code style

- Rust: `cargo fmt`, clippy clean with `-D warnings`, no `unwrap()` on I/O.
- TypeScript: `strict`, no `any`, no unused locals (`npm run typecheck`).
- Comments explain *why*, not *what*; a comment restating the code is deleted.
- Commit messages: imperative, ≤ 72 characters in the subject, body explains the
  trade-off.

## Tests

- Unit tests live next to the code (`#[cfg(test)] mod tests`).
- Distribution-wide behaviour goes in `crates/tuxforge-core/tests/`.
- CLI behaviour goes in `crates/tuxforge-cli/tests/cli.rs`.
- A test must not touch the real `/etc`, must not require root and must not depend
  on network access.

## Translations

Every user-visible string has an English and a Russian version. Rust-side messages
live in `i18n.rs` (the `msg!` table), frontend strings in `lib/i18n.tsx`. Adding a
string to one language and forgetting the other fails to compile — that is
intentional.

## Reporting bugs

Include `tuxforge info --format json`, `tuxforge scan --format json`,
`tuxforge drivers --format json` and the last 200 log lines. They contain no
credentials.
