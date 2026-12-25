# SigmaOS-kernelstub

Atomic ESP kernel/initrd/cmdline sync and systemd-boot entry
management for SigmaOS.

## What it does

`sigmaos-kernelstub sync` discovers kernels under `/lib/modules`,
copies each `vmlinuz`/`bzImage` + matching initrd onto the ESP as
versioned `EFI/Linux/` payloads, writes a systemd-boot Type #1
`.conf` entry under `loader/entries/`, and prunes stale entries.
All writes go through `*.tmp` + rename so the bootloader never sees
a partial file.

```sh
sigmaos-kernelstub sync --dry-run           # plan only
sigmaos-kernelstub sync --json              # machine-readable plan
sigmaos-kernelstub sync --modules DIR --esp DIR --cmdline "..."
sigmaos-kernelstub entries                  # list boot entries
sigmaos-kernelstub prune --keep ID ...      # drop stale entries
```

## Design notes

- **Fixture-testable:** all filesystem access is rooted at `Fs`;
  tests run entirely on tempdir trees.
- **Discovery:** `<modules>/<release>/{vmlinuz,bzImage,vmlinux}` +
  `initrd.img-<release>`; releases sort newest-first lexically.
- **Entries:** `title`/`linux`/`initrd`/`options` fragments render
  and parse round-trip; release strings are sanitized for filenames.
- **Prune discipline:** only `.conf` files under `loader/entries/`
  are candidates; `EFI/Linux/*` payloads are never auto-deleted.

## Safety

`--dry-run` on `sync`; `prune` requires explicit `--keep` ids to
preserve. The tool never mounts filesystems — the ESP must already
be mounted.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

## See Also

- `AGENTS.md` — agent rules and verification gates
- `COMPONENT.toml` — fleet contract
- `STATUS.md` / `AI-AGENT-STATUS.md` — generated status snapshots
