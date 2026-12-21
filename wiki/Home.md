# SigmaOS-dpkg-scansources Wiki

Welcome to the SigmaOS-dpkg-scansources documentation.

dpkg-scansources-compatible Sources index generator: .dsc parsing, Source->Package rename, Directory/checksum synthesis (verified vs dpkg 1.22).

## Pages

- [dpkg-scansources_Wiki](dpkg-scansources_Wiki.md)

## Quick links

- [README](../README.md) — quick-start and usage
- [COMPONENT.toml](../COMPONENT.toml) — SigmaOS component metadata
- [STATUS.md](../STATUS.md) — component status and agent notes

## Debian-track readiness

Ships as a `sigmaos-*` `.deb` in the `trixie-sigmaos` apt overlay
(`scripts/build-deb.sh`, `deb-lintian` CI gate). Open release gates —
signed publish via `SigmaOS-pkgs-deb`, HTTPS hosting via
`SIGMAOS_DEB_REPO_URL`, installed-system `apt install` +
piuparts/autopkgtest verification — are tracked in `STATUS.md`
"Debian-track readiness". Fleet release checklist: SigmaOS-meta
`STATUS.md` "Debian-edition readiness".

## Verification

Differential-verified: 118/118 scenarios identical vs real dpkg-scansources 1.22.6ubuntu6.6.
