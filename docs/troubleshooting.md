# Troubleshooting

## The window does not open

- `WEBKIT_DISABLE_COMPOSITING_MODE=1` fixes most blank-window problems on NVIDIA
  with older WebKitGTK.
- `tuxforge --tui` always works: it needs only a terminal.
- Check the console output of `make dev`; Tauri prints the webview error there.

## "TuxForge needs administrator rights"

Applying requires root. Start the app with `pkexec tuxforge` or run the CLI with
`sudo`. Scanning never needs root, which is why the app starts fine without it and
marks changes as locked instead of silently failing.

## A module shows an error instead of a score

That is by design: a failing probe never aborts the scan. The module card shows the
error text, `tuxforge scan --module <id>` prints the full message and the log has the
underlying command output. Common causes:

| message | cause |
| --- | --- |
| `unsupported on suse` | module not applicable to that base |
| `no battery — desktop machine` | power modules on a desktop |
| `systemctl not found` | no systemd |
| `permission denied` | needs root for a write, not for a scan |

## Rollback did not restore everything

Only files TuxForge wrote are in the backup. If you edited the same file by hand
afterwards, restore the backup first, then re-apply your edit. `tuxforge rollback
--list` shows exactly which paths a backup contains.

## zram is enabled but swap is not used

`zram-generator` (systemd) and `zram-tools` (Debian) are different implementations.
TuxForge picks the generator on systemd distributions and the tools package
elsewhere; a reboot is required either way. `zramctl` shows the device state.

## The score does not change after applying

Scores are computed from a fresh scan; re-run `tuxforge scan`. Some changes only
take effect after a reboot (kernel modules, bootloader, driver swaps) — the UI says
so next to the apply button.

## The AI assistant is greyed out

It is off by default. Enable it in Settings → Local AI, run Ollama
(`ollama serve`) and pull the model you configured. With the setting off, no HTTP
request is ever made — the deterministic log analysis still works.

## Collecting a good bug report

```bash
tuxforge info --format json > info.json
tuxforge scan --format json > scan.json
tuxforge drivers --format json > devices.json
sudo tail -n 200 /var/log/tuxforge.log > log.txt
```

Attach those four files. They contain no credentials.
