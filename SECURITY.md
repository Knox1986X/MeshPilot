# Security policy

TuxForge runs as root and edits system configuration, so security reports are taken
seriously and privately.

## Reporting

Open a private security advisory on GitHub (Security → Advisories → "Report a
vulnerability"), or email the maintainers listed in `Cargo.toml`. Please do not file
a public issue for a vulnerability. You will get an acknowledgement within 72 hours.

Include: affected version, distribution, a minimal reproduction and the impact you
believe it has.

## Threat model

TuxForge is a local tool. It does not listen on a socket, has no daemon and makes no
network requests except:

| request | when | data sent |
| --- | --- | --- |
| `POST http://127.0.0.1:11434/api/generate` | only if `ai.enabled: true` | the prompt you typed, containing log excerpts |
| distribution mirrors | only when you apply the mirrors module | HTTP HEAD/GET to mirror URLs |
| DNS probes | when you scan the DNS module | DNS queries to the configured resolvers |

No telemetry, no analytics, no update pings.

### What TuxForge deliberately does not do

- Read or transmit credentials (SSH keys, VPN configs, rclone tokens, browser data).
- Write outside `/etc`, `/var/lib/tuxforge`, `/usr/share/{applications,backgrounds}`.
- Disable the firewall, SELinux/AppArmor enforcement or secure boot.
- Close the SSH port when enabling the firewall.
- Execute anything downloaded at runtime. All data files are compiled in.

### Privilege boundaries

- Scanning works unprivileged and must never need root.
- Applying requires root; the GUI asks for it through `pkexec`.
- Backups are written as root, mode 0600, in `/var/lib/tuxforge/backups`, which is
  not world-readable.

## Supported versions

The latest release receives security fixes. Report against `main` when possible.

## Hardening a TuxForge install

- Leave `ai.enabled: false` unless you run a local Ollama you trust.
- Install `packaging/tuxforge.sudoers` only for a dedicated group, and only if you
  accept password-less `apply`.
- Audit the log: `sudo tail -f /var/log/tuxforge.log` during the first uses.
