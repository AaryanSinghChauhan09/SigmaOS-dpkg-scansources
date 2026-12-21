# Changelog

## Unreleased

### Added

- ship changelog.Debian.gz in .deb payload (2026-12-20, `528e754`)
- dpkg-deb packaging for the SigmaOS Debian overlay (2026-12-19, `c256385`)
- add -a/-A/--arch filtering, override-file injection, and AAA CLI tests (2026-12-10, `a65e879`)

### Fixed

- strip ELF payload and repair changelog test (2026-12-20, `342b2dc`)
- reference common-licenses/GPL-3 in copyright (2026-12-20, `bee2133`)
- mark tools-sigmaos.sh executable (2026-12-10, `8a9afcf`)

### Changed

- Rewrite as faithful port of upstream dpkg-scansources (2026-12-15, `834544f`)
- dpkg-scansources: Sources index generator, byte-identical vs dpkg 1.22 (2026-12-09, `0107429`)
