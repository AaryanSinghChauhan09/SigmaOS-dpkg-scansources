# AGENTS.md — SigmaOS-dpkg-scansources

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- Output verified against real `dpkg-scansources` (dpkg 1.22.x).
- `Source:` is renamed to `Package:` in output (Sources index format).
- Checksum blocks = computed .dsc line + declared lines verbatim;
  declared checksums are NOT re-verified against disk contents.
- `Directory:` uses the dir argument verbatim (e.g. `.` stays `.`).
