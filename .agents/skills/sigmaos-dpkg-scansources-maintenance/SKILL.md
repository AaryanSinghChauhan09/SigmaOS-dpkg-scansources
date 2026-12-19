---
name: sigmaos-dpkg-scansources-maintenance
description: "Maintain SigmaOS-dpkg-scansources (packaging): dpkg-scansources-compatible Sources index generator: .dsc parsing, Source->Package rename, Directory/checksum synthesis (verified vs dpkg 1.22)"
---

# SigmaOS-dpkg-scansources Maintenance & Parity Skill

Use this skill whenever modifying `SigmaOS-dpkg-scansources` code, manifests, tests, or documentation.

## 1. Current Component Status (Observed)

- **Component:** `SigmaOS-dpkg-scansources` · **Version:** `0.1.0` · **Category:** `packaging` · **Maturity:** `stable`
- **Primary Language:** `Rust` · **Source Files:** 2 (2082 non-empty LOC) · **Dedicated Test Files:** 1
- **Rust Safety Guard (`#![forbid(unsafe_code)]`):** Yes
- **Provides:** `dpkg-scansources`, `sigmaos-dpkg-scansources`
- **Depends On:** None declared
- **Test Evidence:** cargo test: 7 AAA CLI tests green; differential-verified 118/118 scenarios byte-identical vs real dpkg-scansources 1.22.6ubuntu6.6 (stdout/stderr/rc) across 5 harness rounds: getopt quirks, recursive File::Find port (readdir order, LIFO dir stack, follow_skip inode dedup, symlink tops, chdir-parent warnings), deb822 parse incl PGP armor and undef fields, Dpkg::Checksums add_from_file/add_from_control/export, 3 override loaders, perl undef-warning replication; clippy -D warnings clean; fmt clean; `tests/build-deb.sh` green — installs as `/usr/bin/sigmaos-dpkg-scansources` (never `/usr/bin/dpkg-scansources`, dpkg-dev collision); Depends: dpkg, perl
- **Next Milestone:** dpkg-genchanges / dpkg-gencontrol parity ports

## 2. Source of Truth

- `COMPONENT.toml`: component contract (`provides`, `depends_on`), version, and maturity.
- `STATUS.md` & `wiki/`: current working status, connections, and dated roadmap.
- `tools-sigmaos.sh`: fleet interconnect hook.
- Key source files: `src/lib.rs`, `src/main.rs`

## 3. Domain Rules & Open-Source OS Parity (Package Management & Distro Parity)

- **Competitor Parity Benchmarks (Internal Reference Only):** Arch pacman/libalpm + AUR, Debian dpkg/apt/deb822, NixOS declarative manifests, Fedora dnf, openSUSE zypper, FreeBSD pkg.
- **SigmaOS Core Mandates:**
  - **No Demo & No Stub:** ship real, tested code; never leave `todo!()` or dummy outputs.
  - **SigmaOS Identity Only:** never leak upstream/external project names into shipped code, comments, or UI. Maintain `GPL-3.0-or-later`.
  - **SOLID, GRASP & Systems Discipline:** Single Responsibility, Interface Segregation, Separation of Mechanism & Policy, Fail-Fast, Secure Defaults, DRY/KISS/YAGNI.
  - **Git & Security Hygiene:** single `main` branch (feature branches only for isolated tests, merged after passing), zero hardcoded secrets, no stale tags/releases.
- **Domain-Specific Rules:**
  - Validate package names, versions, architectures, and archive paths; reject `/` or `..` path traversal and untrusted symlinks.
  - Never bypass cryptographic signature or checksum verification by default.
  - Use atomic temp-file + fsync + rename for package database and state mutations with RAII rollback on error.
  - Preserve `sigmaos-pm` dispatcher compatibility and fallback bridges across Arch/Debian/RHEL/SUSE/Nix/BSD.

## 4. Known Gaps & Competitor Parity Checklist

- [ ] Verify lockfile/manifest parsing, checksum validation, and failure-path tests.
- [ ] Maintain CLI flag parity (`--dry-run`, `--arch`, `--json`, `-h/--help`).
- [ ] Keep `COMPONENT.toml` `[contract]` `provides`/`depends_on` synced with `SigmaOS/COMPONENTS.toml`.

## 5. Mandatory Verification Gate

Run these checks before committing or marking any change done (never report a check as passing unless run on the final tree):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

When `[contract]` (`provides` or `depends_on`) changes, also run `make verify` in `SigmaOS`.
