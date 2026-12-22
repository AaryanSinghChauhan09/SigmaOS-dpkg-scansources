# SigmaOS-dpkg-scansources Component Wiki

dpkg-scansources-compatible Sources index generator: .dsc parsing, Source->Package rename, Directory/checksum synthesis (verified vs dpkg 1.22)

## Overview

SigmaOS-dpkg-scansources is a SigmaOS component. **Kind:** library · **Category:** packaging

**Provides:** `dpkg-scansources`, `sigmaos-dpkg-scansources`

**Depends on:** (none)

**License:** GPL-3.0-or-later · **Maturity:** stable

**Test evidence:** cargo test: 7 AAA CLI tests green; differential-verified 118/118 scenarios byte-identical vs real dpkg-scansources 1.22.6ubuntu6.6 (stdout/stderr/rc) across 5 harness rounds: getopt quirks, recursive File::Find port (readdir order, LIFO dir stack, follow_skip inode dedup, symlink tops, chdir-parent warnings), deb822 parse incl PGP armor and undef fields, Dpkg::Checksums add_from_file/add_from_control/export, 3 override loaders, perl undef-warning replication; clippy -D warnings clean; fmt clean; tests/build-deb.sh: dpkg-deb pack + --help

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** dpkg-genchanges / dpkg-gencontrol parity ports

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
