# SigmaOS-kernelstub

Atomic ESP kernel/initrd/cmdline synchronization and `systemd-boot` Type #1 entry management for SigmaOS.

## Capabilities (`COMPONENT.toml`)

- **Provides:** `esp-kernel-sync`, `boot-entries`, `kernelstub`
- **Depends on:** `SigmaOS-systemd-boot`
- **License:** `GPL-3.0-or-later`

## Key Features

- **Kernel & Initrd Discovery:** Scans `<modules>/<release>/{vmlinuz,bzImage,vmlinux}` and `initrd.img-<release>` (newest-first).
- **Atomic ESP Staging:** Copies payloads into `EFI/Linux/` and writes `loader/entries/*.conf` via `*.tmp` + `rename`.
- **CLI Modes:** `sync [--dry-run] [--json]`, `entries`, `prune --keep ID...`.

See [kernelstub_Wiki](kernelstub_Wiki) for architecture, safety rules, and roadmap.
