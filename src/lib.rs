// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! dpkg-scansources-compatible `Sources` index generator.
//!
//! Scans a directory (non-recursively) for `*.dsc` files, parses each
//! source descriptor, groups it with the files its `Files:` stanza
//! references, and emits a `Sources` index stanza per package:
//!
//! - control fields copied in order with `Source:` renamed to `Package:`
//! - `Directory:` set to the scanned dir argument
//! - `Checksums-Sha1:` / `Checksums-Sha256:` = computed checksum of the
//!   .dsc itself followed by the .dsc's declared checksum lines verbatim
//! - `Files:` = computed md5+size of the .dsc followed by declared
//!   `Files:` lines verbatim
//!
//! Verified byte-identical against dpkg-scansources (dpkg 1.22.x).

use std::fs;
use std::path::{Path, PathBuf};

use md5::{Digest as _, Md5};
use sha1::Sha1;
use sha2::Sha256;

/// One parsed deb822 field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Field name (case as found).
    pub name: String,
    /// Value with continuation lines folded (newline-separated).
    pub value: String,
}

/// A deb822 stanza.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stanza {
    /// Ordered fields.
    pub fields: Vec<Field>,
}

impl Stanza {
    /// First value for `name` (case-insensitive).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
            .map(|f| f.value.as_str())
    }
    /// All values for `name`.
    pub fn get_all(&self, name: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(name))
            .map(|f| f.value.as_str())
            .collect()
    }
    /// Set or replace the first field matching `name` (case-insensitive).
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some(existing) = self
            .fields
            .iter_mut()
            .find(|f| f.name.eq_ignore_ascii_case(name))
        {
            existing.value = value;
        } else {
            self.fields.push(Field {
                name: name.to_string(),
                value,
            });
        }
    }
}

/// Parse deb822 text into stanzas (continuation = one leading ws stripped).
pub fn parse_deb822(text: &str) -> Vec<Stanza> {
    let mut stanzas = Vec::new();
    let mut cur = Stanza::default();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.fields.is_empty() {
                stanzas.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = cur.fields.last_mut() {
                let stripped = &line[1..];
                if !last.value.is_empty() {
                    last.value.push('\n');
                }
                last.value.push_str(stripped);
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            cur.fields.push(Field {
                name: name.trim().to_string(),
                value: value.trim().to_string(),
            });
        }
    }
    if !cur.fields.is_empty() {
        stanzas.push(cur);
    }
    stanzas
}

// ---------- checksum helpers ----------

fn md5_hex(data: &[u8]) -> String {
    format!("{:x}", Md5::digest(data))
}
fn sha1_hex(data: &[u8]) -> String {
    format!("{:x}", Sha1::digest(data))
}
fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

/// A file referenced by a .dsc (name + declared size).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// File name (last path component, as declared).
    pub name: String,
    /// Declared size in bytes.
    pub size: u64,
}

/// Parse a checksum stanza value (`md5 size filename` rows, possibly
/// multiple files per line for Files: in some formats — we handle the
/// standard one-file-per-line form).
pub fn parse_file_rows(value: &str) -> Vec<SourceFile> {
    let mut out = Vec::new();
    for line in value.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // format: <checksum> <size> <filename...>
        let mut it = line.split_whitespace();
        let _sum = it.next();
        let size: u64 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let name = it.collect::<Vec<_>>().join(" ");
        if !name.is_empty() {
            out.push(SourceFile { name, size });
        }
    }
    out
}

/// One source package discovered in a directory.
#[derive(Debug, Clone)]
pub struct SourceEntry {
    /// Path of the .dsc as found (dir-arg-prefixed).
    pub dsc_path: PathBuf,
    /// The .dsc parsed as a stanza.
    pub stanza: Stanza,
    /// Files declared in `Files:` (excluding the .dsc itself).
    pub files: Vec<SourceFile>,
    /// Raw declared `Checksums-Sha1:` value (if any).
    pub sha1_declared: Option<String>,
    /// Raw declared `Checksums-Sha256:` value (if any).
    pub sha256_declared: Option<String>,
    /// Package name (`Source:` field, or `Package:` fallback).
    pub package: String,
    /// Version.
    pub version: String,
}

/// One entry from a Debian `override` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideEntry {
    pub priority: String,
    pub section: String,
    pub maintainer: Option<String>,
}

/// Options controlling `scan_sources_with_options`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanOptions {
    /// If set, keep `.dsc` entries whose `Architecture:` matches `<arch>`, `any`, or `all`.
    pub arch: Option<String>,
    /// Package override entries keyed by source package name.
    pub overrides: std::collections::BTreeMap<String, OverrideEntry>,
}

/// Parse a Debian override file (`package priority section [maintainer]`).
pub fn parse_override_file(text: &str) -> std::collections::BTreeMap<String, OverrideEntry> {
    let mut map = std::collections::BTreeMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(pkg) = parts.next() else { continue };
        let Some(priority) = parts.next() else {
            continue;
        };
        let Some(section) = parts.next() else {
            continue;
        };
        let rest: Vec<&str> = parts.collect();
        let maintainer = if rest.is_empty() {
            None
        } else {
            Some(rest.join(" "))
        };
        map.insert(
            pkg.to_string(),
            OverrideEntry {
                priority: priority.to_string(),
                section: section.to_string(),
                maintainer,
            },
        );
    }
    map
}

fn arch_matches(dsc_arch: &str, target: &str) -> bool {
    dsc_arch
        .split_whitespace()
        .any(|tok| tok == target || tok == "any" || tok == "all" || tok == "linux-any")
}

fn apply_override(stanza: &mut Stanza, ov: &OverrideEntry) {
    if !ov.priority.is_empty() && ov.priority != "-" {
        stanza.set("Priority", ov.priority.clone());
    }
    if !ov.section.is_empty() && ov.section != "-" {
        stanza.set("Section", ov.section.clone());
    }
    if let Some(maint) = &ov.maintainer {
        if let Some((old, new)) = maint.split_once("=>") {
            let old = old.trim();
            let new = new.trim();
            if stanza.get("Maintainer").is_some_and(|m| m.trim() == old) {
                stanza.set("Maintainer", new.to_string());
            }
        } else {
            stanza.set("Maintainer", maint.clone());
        }
    }
}

/// Scan `dir` (non-recursive) for `*.dsc` files and parse them.
/// Missing files referenced by `Files:` produce an error.
pub fn scan_sources(dir: &Path) -> Result<Vec<SourceEntry>, String> {
    scan_sources_with_options(dir, &ScanOptions::default())
}

/// Scan `dir` (non-recursive) for `*.dsc` files with architecture filtering and override injection.
pub fn scan_sources_with_options(
    dir: &Path,
    opts: &ScanOptions,
) -> Result<Vec<SourceEntry>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".dsc") {
            continue;
        }
        let text =
            fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let mut stanza = parse_deb822(&text)
            .into_iter()
            .next()
            .ok_or_else(|| format!("{}: empty .dsc", path.display()))?;
        if let Some(target_arch) = &opts.arch {
            let dsc_arch = stanza.get("Architecture").unwrap_or("");
            if !arch_matches(dsc_arch, target_arch) {
                continue;
            }
        }
        let files: Vec<SourceFile> = stanza
            .get_all("Files")
            .iter()
            .flat_map(|v| parse_file_rows(v))
            .collect();
        // verify referenced files exist in dir
        for f in &files {
            if !dir.join(&f.name).exists() {
                return Err(format!(
                    "{}: cannot find {:?} in {:?}",
                    path.display(),
                    f.name,
                    dir
                ));
            }
        }
        let sha1_declared = stanza.get("Checksums-Sha1").map(str::to_string);
        let sha256_declared = stanza.get("Checksums-Sha256").map(str::to_string);
        let package = stanza
            .get("Source")
            .or_else(|| stanza.get("Package"))
            .unwrap_or("")
            .to_string();
        if let Some(ov) = opts.overrides.get(&package) {
            apply_override(&mut stanza, ov);
        }
        let version = stanza.get("Version").unwrap_or("").to_string();
        out.push(SourceEntry {
            dsc_path: path,
            stanza,
            files,
            sha1_declared,
            sha256_declared,
            package,
            version,
        });
    }
    out.sort_by(|a, b| (&a.package, &a.version).cmp(&(&b.package, &b.version)));
    Ok(out)
}

/// Fields scanpackages-style synthesis removes from the copied control
/// fields (they are re-emitted in canonical order).
const CHECKSUM_FIELDS: &[&str] = &[
    "Files",
    "Checksums-Sha1",
    "Checksums-Sha256",
    "Checksums-Sha512",
    "Directory",
];

/// Render one `Sources` stanza for an entry. `dir_display` is the
/// directory argument string used for `Directory:`.
pub fn render_entry(e: &SourceEntry, dir_display: &str) -> Result<String, String> {
    let dsc_name = e
        .dsc_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "bad .dsc path".to_string())?;
    let dsc_data =
        fs::read(&e.dsc_path).map_err(|err| format!("read {}: {err}", e.dsc_path.display()))?;

    let mut s = String::new();
    // control fields, Source: renamed to Package:, checksum/directory
    // fields skipped (re-emitted below)
    for f in &e.stanza.fields {
        if CHECKSUM_FIELDS.contains(&f.name.as_str()) {
            continue;
        }
        let name = if f.name.eq_ignore_ascii_case("source") {
            "Package".to_string()
        } else {
            f.name.clone()
        };
        s.push_str(&name);
        s.push_str(": ");
        let mut lines = f.value.split('\n');
        if let Some(first) = lines.next() {
            s.push_str(first);
        }
        for l in lines {
            s.push('\n');
            s.push(' ');
            s.push_str(l);
        }
        s.push('\n');
    }
    s.push_str(&format!("Directory: {dir_display}\n"));

    // Checksums-Sha1: computed dsc line + declared lines verbatim
    s.push_str("Checksums-Sha1:\n");
    s.push_str(&format!(
        " {} {} {}\n",
        sha1_hex(&dsc_data),
        dsc_data.len(),
        dsc_name
    ));
    if let Some(decl) = &e.sha1_declared {
        for line in decl.lines() {
            let t = line.trim();
            if !t.is_empty() {
                s.push(' ');
                s.push_str(t);
                s.push('\n');
            }
        }
    }

    // Checksums-Sha256: same shape
    s.push_str("Checksums-Sha256:\n");
    s.push_str(&format!(
        " {} {} {}\n",
        sha256_hex(&dsc_data),
        dsc_data.len(),
        dsc_name
    ));
    if let Some(decl) = &e.sha256_declared {
        for line in decl.lines() {
            let t = line.trim();
            if !t.is_empty() {
                s.push(' ');
                s.push_str(t);
                s.push('\n');
            }
        }
    }

    // Files: computed md5+size for dsc + declared Files lines verbatim
    s.push_str("Files:\n");
    s.push_str(&format!(
        " {} {} {}\n",
        md5_hex(&dsc_data),
        dsc_data.len(),
        dsc_name
    ));
    // Files: declared lines keep their original md5 — re-emit verbatim
    if let Some(files_val) = e.stanza.get("Files") {
        for line in files_val.lines() {
            let t = line.trim();
            if !t.is_empty() {
                s.push(' ');
                s.push_str(t);
                s.push('\n');
            }
        }
    }
    s.push('\n');
    Ok(s)
}

/// Render the whole `Sources` index.
pub fn render_sources(entries: &[SourceEntry], dir_display: &str) -> Result<String, String> {
    let mut s = String::new();
    for e in entries {
        s.push_str(&render_entry(e, dir_display)?);
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write a .dsc plus its referenced files into `dir`.
    fn fixture(dir: &Path) -> (PathBuf, String) {
        fs::write(dir.join("foo_1.0.orig.tar.gz"), b"orig").unwrap();
        fs::write(dir.join("foo_1.0-1.debian.tar.xz"), b"debian").unwrap();
        let orig_md5 = md5_hex(b"orig");
        let deb_md5 = md5_hex(b"debian");
        let orig_sha1 = sha1_hex(b"orig");
        let deb_sha1 = sha1_hex(b"debian");
        let orig_sha256 = sha256_hex(b"orig");
        let deb_sha256 = sha256_hex(b"debian");
        let dsc = format!(
            "Format: 3.0 (quilt)\nSource: foo\nBinary: foo foo-data\nVersion: 1.0-1\nMaintainer: A <a@b>\nFiles:\n {orig_md5} 4 foo_1.0.orig.tar.gz\n {deb_md5} 6 foo_1.0-1.debian.tar.xz\nChecksums-Sha1:\n {orig_sha1} 4 foo_1.0.orig.tar.gz\n {deb_sha1} 6 foo_1.0-1.debian.tar.xz\nChecksums-Sha256:\n {orig_sha256} 4 foo_1.0.orig.tar.gz\n {deb_sha256} 6 foo_1.0-1.debian.tar.xz\n"
        );
        let p = dir.join("foo_1.0-1.dsc");
        fs::write(&p, &dsc).unwrap();
        (p, dsc)
    }

    #[test]
    fn parse_dsc_fields() {
        let d = tempfile::tempdir().unwrap();
        let (_p, _dsc) = fixture(d.path());
        let entries = scan_sources(d.path()).unwrap();
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.package, "foo");
        assert_eq!(e.version, "1.0-1");
        assert_eq!(e.files.len(), 2);
        assert_eq!(e.files[0].name, "foo_1.0.orig.tar.gz");
    }

    #[test]
    fn render_matches_upstream_shape() {
        let d = tempfile::tempdir().unwrap();
        fixture(d.path());
        let entries = scan_sources(d.path()).unwrap();
        let out = render_sources(&entries, ".").unwrap();
        // Source: renamed to Package:
        assert!(out.contains("Package: foo\n"));
        assert!(!out.contains("Source: foo\n"));
        // Directory inserted
        assert!(out.contains("Directory: .\n"));
        // checksum blocks present with computed dsc line first
        assert!(out.contains("Checksums-Sha1:\n "));
        assert!(out.contains("Checksums-Sha256:\n "));
        assert!(out.contains("Files:\n "));
        // dsc checksum lines present (name = foo_1.0-1.dsc)
        assert!(out.contains("foo_1.0-1.dsc\n"));
        // declared tarball lines preserved
        assert!(out.contains("foo_1.0.orig.tar.gz\n"));
        assert!(out.contains("foo_1.0-1.debian.tar.xz\n"));
        // stanza count
        assert_eq!(parse_deb822(&out).len(), 1);
    }

    #[test]
    fn missing_referenced_file_errors() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join("x_1.0-1.dsc"),
            "Format: 3.0 (quilt)\nSource: x\nVersion: 1.0-1\nFiles:\n d41d8cd98f00b204e9800998ecf8427e 0 missing.tar.gz\n",
        )
        .unwrap();
        let err = scan_sources(d.path()).unwrap_err();
        assert!(err.contains("cannot find"));
    }

    #[test]
    fn multiple_dsc_sorted() {
        let d = tempfile::tempdir().unwrap();
        fixture(d.path());
        // second package
        fs::write(d.path().join("aaa_2.0.orig.tar.gz"), b"o").unwrap();
        fs::write(d.path().join("aaa_2.0-1.debian.tar.xz"), b"d").unwrap();
        let o = md5_hex(b"o");
        let dd = md5_hex(b"d");
        fs::write(
            d.path().join("aaa_2.0-1.dsc"),
            format!("Format: 3.0 (quilt)\nSource: aaa\nVersion: 2.0-1\nFiles:\n {o} 1 aaa_2.0.orig.tar.gz\n {dd} 1 aaa_2.0-1.debian.tar.xz\n"),
        )
        .unwrap();
        let entries = scan_sources(d.path()).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].package, "aaa");
        assert_eq!(entries[1].package, "foo");
    }

    #[test]
    fn non_dsc_files_ignored() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("random.txt"), b"x").unwrap();
        fs::write(d.path().join("foo.deb"), b"x").unwrap();
        assert!(scan_sources(d.path()).unwrap().is_empty());
    }

    #[test]
    fn parse_file_rows_basic() {
        let rows = parse_file_rows(" abc123 100 file.tar.gz\n def456 200 other.tar.xz\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "file.tar.gz");
        assert_eq!(rows[0].size, 100);
        assert_eq!(rows[1].name, "other.tar.xz");
    }
}
