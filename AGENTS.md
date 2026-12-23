# AGENTS.md — SigmaOS-dpkg-scansources

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- Faithful port of the reference `dpkg-scansources` perl script +
  `Dpkg::Control` (HashCore parse/output, CTRL_DSC→CTRL_REPO_SRC field
  order), `Dpkg::Checksums` (md5/sha1/sha256 add_from_file /
  add_from_control / export_to_control) and `File::Find`
  (follow=>1, follow_skip=>2) semantics (dpkg 1.22.x).
- Getopt::Long `posix_default bundling_values no_ignorecase` quirks:
  `--HELP`/`--deb`/`--se` do not abbreviate, single-char long options
  resolve to shorts, `--` ends options, usageerr exits 2.
- File::Find port: raw readdir order, dirs pushed forward → popped
  LIFO (reverse sibling order), `wanted()` matches `$_` = basename
  (top-level dir gets `$_="."`), dir wanted() deferred to pop time,
  non-dir tops get absolute names + chdir-parent check
  ("Couldn't chdir ... at line 307"), top symlinks resolve (dir→skip,
  file→resolved name, dangling→skip), follow_skip inode dedup.
- perl undef semantics: missing/undef Source, Package, Maintainer and
  field values reproduce upstream `use warnings` diagnostics verbatim
  (dpkg-scansources lines 249/259/267/322, HashCore.pm 254/382).
  Sort-warning ordering delegates to perl for undef-key cases since
  pp_sort's natural-run mergesort comparison sequence is
  algorithm-specific.
- Directory = prefix + dirname(find-name) verbatim, trailing slashes
  stripped, '.' if empty; checksum keys use the basename.
- Directory arguments read as empty (perl readline on dir); .dsc
  directories die 'cannot close ... Is a directory' via the
  HashCore::load close check.
- Differential-verified: 118/118 scenarios identical vs real
  dpkg-scansources 1.22.6ubuntu6.6.

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-scansources-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
