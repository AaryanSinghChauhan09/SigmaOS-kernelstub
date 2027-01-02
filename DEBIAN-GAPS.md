# SigmaOS-kernelstub — Gaps to Become a Complete Debian Linux Distribution Component

> **Component:** `SigmaOS-kernelstub` · **Language:** `rust` · **Declared Status:** `Beta`
> **Description:** Atomic ESP kernel/initrd/cmdline sync and systemd-boot entry management for SigmaOS

## Current Debian-Track Readiness Snapshot

- **`.deb` Builder (`scripts/build-deb.sh` / `debian/control`):** Present
- **Registered in `SigmaOS-pkgs-deb` (`trixie-sigmaos`):** Yes
- **`debian/` Packaging Metadata:** Present
- **Tests (`tests/` or inline):** Present
- **CI Workflows (`.github/workflows/`):** Present
- **Wiki Staging (`wiki/Home.md`):** Present
- **Rust Memory Safety:** Enforced (`#![forbid(unsafe_code)]`)
- **Contract Provides:** `esp-kernel-sync`, `boot-entries`, `kernelstub`
- **Contract Depends On:** `SigmaOS-systemd-boot`
- **Next Declared Milestone:** loader.conf default/timeout management, UKI (unified kernel image) support, BLS Type #2 entries, snapper-style boot snapshot retention

## Gaps to Fill for Full Debian Distribution Parity

- [x] **Clean-room `piuparts` & `autopkgtest` (DEP-8):** Added `debian/tests/control` (DEP-8 `Tests: smoke Depends: sigmaos-kernelstub`) and `debian/tests/smoke` (checks: binary present, `--help`/`--version` exit 0, `sync --dry-run` with mock kernel exits 0, `entries` with empty ESP exits 0, `--json sync --dry-run` emits JSON). Smoke verified locally.
- [ ] **Reproducible build & multiarch parity:** Verify deterministic output with pinned `SOURCE_DATE_EPOCH` and cross-build parity for both `amd64` and `arm64`.

## References

- [SigmaOS Debian Edition & Packaging Guide](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Debian-Edition-And-Packaging-Guide)
- [SigmaOS Debian & Derivatives Gap Analysis](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki/Debian-And-Derivatives-Gap-Analysis)
- [SigmaOS-pkgs-deb Overlay](https://github.com/AaryanSinghChauhan09/SigmaOS-pkgs-deb)
- [SigmaOS-ISO Live & Installer](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO)
