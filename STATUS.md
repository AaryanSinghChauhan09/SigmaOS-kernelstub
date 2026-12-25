# SigmaOS-kernelstub — Status, Connections & AI Agent Rules

> **Last Inspected:** 2026-12-25 · **License:** `GPL-3.0-or-later` · **Maturity:** `Beta`

## 1. Current Working Status

- **Description:** Atomic ESP kernel/initrd/cmdline sync and systemd-boot entry management
- **Category / Domain:** `system` (Boot & Platform)
- **Primary Language:** `Rust` · **Rust Safety Guard (`#![forbid(unsafe_code)]`):** Yes
- **CLI:** `sigmaos-kernelstub sync|entries|prune` with `--dry-run`,
  `--json`, `--modules`, `--esp`, `--cmdline`, `--prefix`, `--keep`.

## 2. Connections

- **Provides:** esp-kernel-sync, boot-entries, kernelstub
- **Depends On:** SigmaOS-systemd-boot

## 3. AI Agent Rules & Competitor Parity

- Read `.agents/skills/sigmaos-kernelstub-maintenance/SKILL.md` before making changes.
- **Comparable Open-Source OS Benchmarks:** kernelstub (Pop!_OS),
  kernel-install(8), Boot Loader Specification Type #1/#2 entries,
  grub-mkconfig, snapper boot snapshots.
- Follow SigmaOS engineering standards: no stubs, SigmaOS identity only, single `main` branch, zero hardcoded secrets, AAA + FIRST tests.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Test evidence:** 10 AAA tests (discover/plan/apply/prune/
  dry-run/entry roundtrip on fixture ESP trees) + scaffold suite;
  fmt/clippy clean; end-to-end CLI smoke test verified.
- Next milestones: `loader.conf` default/timeout management, UKI
  support, BLS Type #2 entries, boot snapshot retention.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state +
  fleet connections), `COMPONENT.toml` (contract), `README.md`,
  `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
