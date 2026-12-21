# Command line

```bash
tuxforge                      # GUI if a display exists, otherwise the TUI
tuxforge --tui                # terminal UI (ratatui)
tuxforge scan                 # read-only scan, score and findings
tuxforge apply --profile laptop --dry-run
sudo tuxforge apply --profile laptop --yes
tuxforge drivers --problems
tuxforge benchmark --before
tuxforge rollback --last
```

## Exit codes

| code | meaning |
| --- | --- |
| 0 | success (scan completed, apply finished with no failures) |
| 1 | partial failure: one or more modules failed or the user aborted |
| 2 | fatal error: bad arguments, unsupported system, no permission |

Scripts can rely on `0`/non-`0` only; the message text is not stable, the
`--format json` output is.

## Commands

### `scan`
```
--module <ID>    limit to specific modules (repeatable)
--findings-only  skip the score breakdown
--format json    machine-readable ScanSummary
```

### `apply`
```
--profile <NAME>  built-in name or path to a YAML profile
--module <ID>     specific modules (repeatable)
--all             every module that supports this system
--yes             skip the confirmation prompt
--dry-run         show the plan, write nothing
--explain         print why each module matters
```
Without any selector the profile from `default_profile` in the config is used.

### `drivers`
```
--scan                rescan devices (default)
--problems            only devices that need attention
--install-recommended install the recommended driver for each suboptimal device
```

### `benchmark`
```
--before    label this run "before"
--after     label this run "after" and compare with the previous one
--full      also collect boot time and app launch measurements
```

### `clean`
`tuxforge clean --journal-days 14` measures first, then asks before deleting.
Package caches, the journal, thumbnails and old kernels are reported separately.

### `export` / `import`
`tuxforge export my.yaml` writes a `MachineBundle`: hostname, distribution, kernel,
CPU, RAM, GPUs, packages and module choices. Imports are advisory — nothing is
applied, and the CLI prints what the other machine had.

### `rollback`
```
--last            most recent backup
--module <ID>     last backup of one module
--id <BACKUP>     a specific backup id
--list            list backups and exit
```

### `doctor`
Runs the troubleshooter, log diagnostics, port inventory, health checks and radio
kill-switch probes and prints only what is wrong.

### `modules`
Lists every module by category. `--category network` filters.

### `config`
`--show` prints the effective YAML configuration, `--write-defaults` writes it to
`~/.config/tuxforge/config.yaml`.

### `snapshot create` / `snapshot list`
Groups the existing backups into a named restore point:

```bash
sudo tuxforge snapshot create before-gaming
```

### `backups --prune`
Deletes all but the newest `backup_retention` backups.

## Global flags

| flag | effect |
| --- | --- |
| `--format text\|json` | JSON for scripting, text for humans |
| `--lang en\|ru` | interface language, overriding `$LANG` |
| `--dry-run` | applies to every subcommand |
| `--explain` | adds the "why" text |
| `--quiet` / `--verbose` | log level |
| `--config <FILE>` | use another config file |
| `--remote user@host,...` | run the same command over SSH |

## Remote mode

```bash
tuxforge --remote admin@server1,admin@server2 --profile server apply --dry-run
```

Each host is contacted with `ssh`, the command is forwarded verbatim (minus
`--remote`) and its output is printed under a host header. The local machine is not
scanned in this mode. Failures on one host do not stop the others, but the exit code
becomes `1`.

## Environment

| variable | purpose |
| --- | --- |
| `TUXFORGE_ROOT` | treat this directory as `/` (tests, chroots, rescue systems) |
| `TUXFORGE_ASSUME_YES` | `1` = never prompt (CI) |
| `TUXFORGE_SUDO_NONINTERACTIVE` | `1` = never ask for a sudo password |
| `TUXFORGE_LOG` | `tracing` filter, e.g. `tuxforge=debug` |
| `NO_COLOR` | disable ANSI colours |
