# SigmaOS-kernelstub — Architecture & Maintenance Guide

## Overview

`SigmaOS-kernelstub` implements atomic EFI System Partition (ESP) kernel, initrd, and kernel-cmdline synchronization for SigmaOS, keeping `loader/entries/*.conf` consistent with installed kernels under `/lib/modules`.

## Architecture & Design Principles

- **Atomic Writes:** All ESP payloads and Type #1 boot entries are written via temporary files + rename so bootloaders never observe partial state.
- **Dry-Run & JSON Parity:** `sync --dry-run` and `sync --json` emit deterministic plans without mutating the ESP.
- **Safety:** `#![forbid(unsafe_code)]`; never mounts/unmounts filesystems automatically; `prune` requires explicit `--keep` IDs.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test --offline
```

## Roadmap

1. `loader.conf` default/timeout management.
2. Unified Kernel Image (UKI) & BLS Type #2 entry generation.
3. Boot snapshot retention aligned with `SigmaOS-snapshot`.
