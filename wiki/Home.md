# SigmaOS-dpkg-scansources

dpkg-scansources-compatible Sources index generator: .dsc parsing, Source->Package rename, Directory/checksum synthesis (verified vs dpkg 1.22)

**Status:** Stable · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `dpkg-scansources`, `sigmaos-dpkg-scansources`
- **Depends on:** none declared
- **Test evidence:** `cargo test: 7 AAA CLI tests green; differential-verified 118/118 scenarios byte-identical vs real dpkg-scansources 1.22.6ubuntu6.6 (stdout/stderr/rc) across 5 harness rounds: getopt quirks, recursive File::Find port (readdir order, LIFO dir stack, follow_skip inode dedup, symlink tops, chdir-parent warnings), deb822 parse incl PGP armor and undef fields, Dpkg::Checksums add_from_file/add_from_control/export, 3 override loaders, perl undef-warning replication; clippy -D warnings clean; fmt clean; tests/build-deb.sh: dpkg-deb pack + --help`
- **Next milestone:** dpkg-genchanges / dpkg-gencontrol parity ports

## Overview

Category: packaging
Kind: library
Language: Rust

`dpkg-scansources`-compatible `Sources` index generator. Scans a
directory (non-recursive) for `*.dsc` files and emits one stanza per
source package:

- control fields copied in order; `Source:` renamed to `Package:`
- `Directory:` set to the scanned dir argument
- `Checksums-Sha1:`/`Checksums-Sha256:`/`Files:` each get a computed
  line for the .dsc itself followed by the declared lines verbatim
- missing `Files:`-referenced files are an error
- stanzas sorted by (Package, Version)

## Usage

```sh
dpkg-scansources source-dir > Sources
```

## Library

`parse_deb822`, `parse_file_rows`, `scan_sources`, `render_entry`,
`render_sources`, `SourceEntry`, `Stanza`.

## Packaging

`scripts/build-deb.sh` builds the binary with cargo and packs it as
`sigmaos-dpkg-scansources_<ver>_<arch>.deb` via `dpkg-deb` for the
SigmaOS Debian overlay (`SigmaOS-pkgs-deb`, suite `trixie-sigmaos`).
The binary installs as `/usr/bin/sigmaos-dpkg-scansources` —
deliberately **not** `/usr/bin/dpkg-scansources` — so it cannot
collide with `dpkg-dev`. Depends: `dpkg`, `perl`. `tests/build-deb.sh`
verifies the package. Flags: `--debug`, `--output=DIR`,
`--version=VER` (default `0.1.0-1` from `Cargo.toml`).

## What's next

- Declared next milestone: dpkg-genchanges / dpkg-gencontrol parity ports
- Regression-watch: keep parity audits green, respond to fleet issues, and document behavior changes in `wiki/`.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- SigmaOS-dpkg-scanpackages — binary Packages index sibling
- SigmaOS-dpkg-buildpackage — package build pipeline
- SigmaOS-dget — source fetcher

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-dpkg-scansources)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
