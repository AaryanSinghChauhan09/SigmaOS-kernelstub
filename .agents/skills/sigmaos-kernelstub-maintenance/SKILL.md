---
name: sigmaos-kernelstub-maintenance
description: Maintenance rules, current status, competitor gap analysis, and verification gates for SigmaOS-kernelstub.
---

# SigmaOS-kernelstub — Component Maintenance Skill

Use this skill whenever modifying `SigmaOS-kernelstub` code, tests, manifests, or documentation.

## 1. Component Identity

| Field | Value |
|-------|-------|
| **Name** | `SigmaOS-kernelstub` |
| **Kebab** | `kernelstub` |
| **Description** | Atomic ESP kernel/initrd/cmdline sync and systemd-boot entry management |
| **Version** | 0.1.0 |
| **Kind** | component |
| **Category** | System |
| **Language** | rust |
| **License** | GPL-3.0-or-later |
| **Tier** | Tier 2 |
| **Provides** | esp-kernel-sync, boot-entries, kernelstub |
| **Depends on** | SigmaOS-systemd-boot |

## 2. Current Status

- **Working State:** Implemented — `src/stub.rs` (`Fs` root
  abstraction, `discover_kernels`, `plan_sync`, `apply_sync`,
  `prune_entries`, `sync_all`, `BootEntry` render/parse) +
  `src/main.rs` CLI (`sync`, `entries`, `prune`).
- **Maturity:** Beta
- **Test Evidence:** 10 AAA tests on fixture ESP/module trees;
  fmt/clippy clean; end-to-end CLI smoke test (dry-run + real sync +
  entries listing) verified.
- **Next Milestone:** `loader.conf` default/timeout management, UKI
  (unified kernel image) support, BLS Type #2 entries, snapper-style
  boot snapshot retention.
- **CI Workflows:** see `.github/workflows/component-ci.yml`
- **Git State:** `main`, committed locally (GitHub publication pending
  repo-create rate limit).

## 3. Rules & Guidelines

### 3.1 Non-Negotiable Directives (all SigmaOS repos)

- **SigmaOS Identity Only:** no upstream distro names in shipped code/CLI/docs.
- **No Demo, No Stub:** real tested code only.
- **No Unsafe Code:** `#![forbid(unsafe_code)]` enforced.
- **GPL-3.0-or-later.**
- **Zero Hardcoded Secrets.**

### 3.2 Component-Specific Rules

- **Atomicity:** payloads and entries are written to `*.tmp` then
  renamed — bootloaders must never observe a half-written file.
  Preserve this invariant for every new artifact type.
- **Path safety:** ESP-relative destinations are generated, never
  taken from untrusted input; release strings are sanitized
  (`/`, `\`, space → `-`) before entering filenames.
- **Test isolation:** all FS access goes through `Fs`; tests build
  fixture trees under `temp_dir`. Never touch the real ESP in tests.
- **Prune discipline:** `prune_entries` only removes `.conf` files
  under `loader/entries/` not in the keep set; payload cleanup is a
  separate explicit step (do not auto-delete `EFI/Linux/*` payloads
  that other entries may reference).

### 3.3 Build & Test Commands

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

### 3.4 Competitor Gap Analysis (Pop!_OS kernelstub row)

| Capability | kernelstub-class | SigmaOS-kernelstub |
|---|---|---|
| ESP kernel/initrd sync | atomic copy + entries | implemented (tmp+rename) |
| systemd-boot .conf entries | Type #1 fragments | implemented (render/parse) |
| Stale entry pruning | keep-set based | implemented |
| loader.conf management | default/timeout | missing (next) |
| UKI support | unified images | missing (next) |
| Boot snapshot retention | snapper integration | missing (next) |

### 3.5 Security & Documentation Notes

- `--dry-run` plans without writes; `--json` for installer scripting.
- ESP writes require the ESP to be mounted; the tool never mounts
  filesystems itself (mechanism vs policy).

## 4. Verification Checklist Before Commit

- [ ] `cargo fmt --all -- --check` clean
- [ ] `cargo clippy --all-targets --all-features -- -D warnings` clean
- [ ] `cargo test` green (AAA tests for every new path)
- [ ] `COMPONENT.toml` maturity/test_evidence updated
- [ ] `STATUS.md` / `AI-AGENT-STATUS.md` regenerated
- [ ] Commit on `main`, push `origin main` (once GitHub repo exists)
