# Tests

Three layers, all runnable without root and without touching the host:

| Where | What |
| --- | --- |
| `crates/tuxforge-core/src/**` (`#[cfg(test)]`) | unit tests next to the code |
| `crates/tuxforge-core/tests/` | distribution matrix, engine behaviour across twelve `os-release` files |
| `crates/tuxforge-cli/tests/` | the real binary, run against a fixture root |
| `tests/integration/smoke.sh` | end-to-end shell smoke test, also usable by hand |

`tests/fixtures/` holds real `os-release` files (Ubuntu, Debian, Mint, Pop!_OS,
Zorin, Fedora, Rocky, Arch, EndeavourOS, Manjaro, openSUSE Leap and Tumbleweed).
They are the input for the matrix test, which is why adding a distribution is cheap:
drop a file in here and add one line to `crates/tuxforge-core/tests/distro_matrix.rs`.

## Running

```bash
cargo test --workspace            # everything
tests/integration/smoke.sh        # CLI end to end
make test                         # cargo test + tsc + vite build
```

## Rules

1. No test may write outside its temporary directory. `SystemContext` is built over
   a fixture root and the executor is a mock.
2. No test may require network access.
3. A test that needs root is a bug — fix the module so it degrades gracefully.
4. Every module gets at least a `scan()` test on a fixture root.
