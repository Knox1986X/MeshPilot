# Profiles

A profile is a list of module ids plus optional per-module settings, so you can say
"make this a gaming machine" instead of picking twenty checkboxes.

## Built-in profiles

| profile | for | highlights |
| --- | --- | --- |
| `desktop` | general workstation | zram, schedutil, BBR, fonts, dev toolchain |
| `laptop` | battery life | TLP + 80 % charge threshold, powersave with `balance_power`, USB autosuspend |
| `gaming` | frame pacing | performance governor, GameMode, MangoHud, Vulkan, shader cache, zram |
| `server` | headless | conservative sysctl, firewall, unattended upgrades, no desktop modules |
| `old_hardware` | 4 GB and a spinning disk | aggressive zram, early writeback, lighter services, no compositor tweaks |
| `privacy` | minimal telemetry | hosts blocklist, DNS, hardened browser policy, no phone/cloud integrations |

`tuxforge info` suggests one of these from the detected hardware.

## Selecting modules

```yaml
name: studio
description: Audio workstation tweaks
extends: desktop
modules:
  kernel:
    enabled: true
    preset: performance
  cpu:
    enabled: true
    settings:
      governor: performance
      energy_performance_preference: performance
  updates:
    enabled: false
```

- `extends` merges one level of an existing profile.
- `enabled: false` removes a module inherited from the parent, which is how
  `server` turns off the desktop modules.
- `preset` selects a sysctl group; `settings` are module-specific (governor,
  DNS providers, charge threshold).

## Applying

```bash
sudo tuxforge apply --profile studio            # from ./studio.yaml or /etc/tuxforge/profiles
sudo tuxforge apply --profile gaming --dry-run  # see the plan first
```

Profiles are resolved before anything runs: an unknown module id is reported, not
ignored, and a profile that selects nothing is rejected.

## Where profiles live

| path | purpose |
| --- | --- |
| `crates/tuxforge-core/profiles/*.yaml` | built-ins, compiled into the binary |
| `/etc/tuxforge/profiles/*.yaml` | system-wide, visible to every user |
| `/var/lib/tuxforge/profiles/*.yaml` | written by `tuxforge export` |

## Moving to a new machine

```bash
# on the old machine
tuxforge export machine.yaml
# on the new one
tuxforge import machine.yaml
```

`import` shows the old hardware and package list and never applies anything by
itself: hardware differs, so the decision stays with you.
