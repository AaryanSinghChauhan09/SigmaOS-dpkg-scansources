#![forbid(unsafe_code)]
//! dpkg-scansources — faithful port of the reference perl tool
//! (dpkg 1.22.x): scans a directory tree for `*.dsc` files, applies
//! override files, and emits a `Sources` index on stdout.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicI32, Ordering};

// ---------------------------------------------------------------------------
// perl $! / diagnostics model (same as sibling dpkg-dev ports)
// ---------------------------------------------------------------------------

static LAST_ERRNO: AtomicI32 = AtomicI32::new(0);

fn record_errno(e: &std::io::Error) {
    LAST_ERRNO.store(e.raw_os_error().unwrap_or(0), Ordering::Relaxed);
}

fn errno_string() -> String {
    let n = LAST_ERRNO.load(Ordering::Relaxed);
    let s = std::io::Error::from_raw_os_error(if n == 0 { 2 } else { n }).to_string();
    s.split(" (os error").next().unwrap_or(&s).to_string()
}

/// perl `die` exit status: `$!` or 255 when errno is 0.
/// Emit a perl `use warnings` diagnostic in the exact upstream format:
/// "<msg> at <file> line <n>.\n"
fn perl_warn(file: &str, line: u32, msg: &str) {
    eprintln!("{} at {} line {}.", msg, file, line);
}

fn errno_string_of(e: &std::io::Error) -> String {
    let n = e.raw_os_error().unwrap_or(0);
    let s = std::io::Error::from_raw_os_error(if n == 0 { 2 } else { n }).to_string();
    s.split(" (os error").next().unwrap_or(&s).to_string()
}

fn die_status() -> i32 {
    let n = LAST_ERRNO.load(Ordering::Relaxed);
    if n != 0 {
        n
    } else {
        255
    }
}

#[derive(Debug)]
struct Die(String);

impl Die {
    fn message(&self) -> &str {
        &self.0
    }
}

fn ensure_report_mode() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Dpkg::ErrorHandling probes whether stderr is a tty for color;
        // on non-tty the failed `-t` leaves ENOTTY(25) in $!.
        if !std::io::IsTerminal::is_terminal(&std::io::stderr()) {
            LAST_ERRNO.store(25, Ordering::Relaxed);
        }
    });
}

fn report_line(prog: &str, kind: &str, msg: &str) -> String {
    format!("{prog}: {kind}: {msg}")
}

fn error_die(prog: &str, msg: &str) -> Die {
    ensure_report_mode();
    Die(format!("{}\n", report_line(prog, "error", msg)))
}

fn warning_msg(prog: &str, msg: &str) {
    ensure_report_mode();
    let _ = writeln!(std::io::stderr(), "{}", report_line(prog, "warning", msg));
}

fn warn_die(_prog: &str, d: &Die) {
    // perl `warn $@` — message already ends with newline.
    ensure_report_mode();
    let _ = write!(std::io::stderr(), "{}", d.message());
}

fn usageerr(prog: &str, msg: &str) -> ! {
    ensure_report_mode();
    let _ = writeln!(std::io::stderr(), "{}", report_line(prog, "error", msg));
    let _ = writeln!(std::io::stderr());
    let _ = writeln!(
        std::io::stderr(),
        "Use --help for program usage information."
    );
    std::process::exit(2);
}

fn prog_name(argv0: &str) -> String {
    argv0.rsplit('/').next().unwrap_or(argv0).to_string()
}

// ---------------------------------------------------------------------------
// Dpkg::Control::Hash — stanza storage (canonical field names)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Stanza {
    /// (canonical name, lowercase key, value) in insertion order.
    /// value None = perl undef.
    fields: Vec<(String, String, Option<String>)>,
    index: HashMap<String, usize>,
    out_order: Vec<String>,
    allow_pgp: bool,
    is_pgp_signed: bool,
}

impl Stanza {
    fn get(&self, name: &str) -> Option<&str> {
        self.index
            .get(&name.to_lowercase())
            .and_then(|&i| self.fields[i].2.as_deref())
    }

    fn exists(&self, name: &str) -> bool {
        self.index.contains_key(&name.to_lowercase())
    }

    /// tied-hash STORE: canonicalize name, overwrite or append.
    fn set(&mut self, name: &str, value: Option<String>) {
        let canon = field_capitalize(name);
        let k = canon.to_lowercase();
        if let Some(&i) = self.index.get(&k) {
            self.fields[i].2 = value;
        } else {
            self.index.insert(k.clone(), self.fields.len());
            self.fields.push((canon, k, value));
        }
    }

    /// append "\n<line>" to an existing field (parse continuation).
    /// On an undef value perl warns (HashCore.pm line 254) then the
    /// result is "\n<line>".
    fn append(&mut self, key_lc: &str, line: &str) {
        if let Some(&i) = self.index.get(key_lc) {
            match &mut self.fields[i].2 {
                Some(v) => {
                    v.push('\n');
                    v.push_str(line);
                }
                None => {
                    perl_warn(
                        "/usr/share/perl5/Dpkg/Control/HashCore.pm",
                        254,
                        "Use of uninitialized value in concatenation (.) or string",
                    );
                    self.fields[i].2 = Some(format!("\n{}", line));
                }
            }
        }
    }

    fn delete(&mut self, name: &str) {
        let k = name.to_lowercase();
        if self.index.remove(&k).is_some() {
            let mut nf = Vec::new();
            let mut ni = HashMap::new();
            for (d, l, v) in self.fields.drain(..) {
                if l != k {
                    ni.insert(l.clone(), nf.len());
                    nf.push((d, l, v));
                }
            }
            self.fields = nf;
            self.index = ni;
        }
    }
}

fn field_capitalize(name: &str) -> String {
    let lower = name.to_lowercase();
    match lower.as_str() {
        "architectures" => return "Architectures".into(),
        "auto-built-package" => return "Auto-Built-Package".into(),
        "binary" => return "Binary".into(),
        "binary-only" => return "Binary-Only".into(),
        "binary-only-changes" => return "Binary-Only-Changes".into(),
        "breaks" => return "Breaks".into(),
        "bugs" => return "Bugs".into(),
        "build-architecture" => return "Build-Architecture".into(),
        "build-conflicts" => return "Build-Conflicts".into(),
        "build-conflicts-arch" => return "Build-Conflicts-Arch".into(),
        "build-conflicts-indep" => return "Build-Conflicts-Indep".into(),
        "build-date" => return "Build-Date".into(),
        "build-depends" => return "Build-Depends".into(),
        "build-depends-arch" => return "Build-Depends-Arch".into(),
        "build-depends-indep" => return "Build-Depends-Indep".into(),
        "build-essential" => return "Build-Essential".into(),
        "build-kernel-version" => return "Build-Kernel-Version".into(),
        "build-origin" => return "Build-Origin".into(),
        "build-path" => return "Build-Path".into(),
        "build-profiles" => return "Build-Profiles".into(),
        "build-tainted-by" => return "Build-Tainted-By".into(),
        "built-for-profiles" => return "Built-For-Profiles".into(),
        "built-using" => return "Built-Using".into(),
        "butautomaticupgrades" => return "ButAutomaticUpgrades".into(),
        "changed-by" => return "Changed-By".into(),
        "changelogs" => return "Changelogs".into(),
        "changes" => return "Changes".into(),
        "checksums-md5" => return "Checksums-Md5".into(),
        "checksums-sha1" => return "Checksums-Sha1".into(),
        "checksums-sha256" => return "Checksums-Sha256".into(),
        "classes" => return "Classes".into(),
        "closes" => return "Closes".into(),
        "codename" => return "Codename".into(),
        "comment" => return "Comment".into(),
        "components" => return "Components".into(),
        "conffiles" => return "Conffiles".into(),
        "config-version" => return "Config-Version".into(),
        "conflicts" => return "Conflicts".into(),
        "copyright" => return "Copyright".into(),
        "date" => return "Date".into(),
        "depends" => return "Depends".into(),
        "description" => return "Description".into(),
        "directory" => return "Directory".into(),
        "disclaimer" => return "Disclaimer".into(),
        "distribution" => return "Distribution".into(),
        "enhances" => return "Enhances".into(),
        "environment" => return "Environment".into(),
        "essential" => return "Essential".into(),
        "features" => return "Features".into(),
        "filename" => return "Filename".into(),
        "files" => return "Files".into(),
        "format" => return "Format".into(),
        "homepage" => return "Homepage".into(),
        "installed-build-depends" => return "Installed-Build-Depends".into(),
        "installed-size" => return "Installed-Size".into(),
        "installer-menu-item" => return "Installer-Menu-Item".into(),
        "kernel-version" => return "Kernel-Version".into(),
        "label" => return "Label".into(),
        "license" => return "License".into(),
        "maintainer" => return "Maintainer".into(),
        "md5sum" => return "MD5sum".into(),
        "multi-arch" => return "Multi-Arch".into(),
        "no-support-for-architecture-all" => return "No-Support-for-Architecture-all".into(),
        "notautomatic" => return "NotAutomatic".into(),
        "origin" => return "Origin".into(),
        "package" => return "Package".into(),
        "package-list" => return "Package-List".into(),
        "package-type" => return "Package-Type".into(),
        "parent" => return "Parent".into(),
        "pre-depends" => return "Pre-Depends".into(),
        "priority" => return "Priority".into(),
        "protected" => return "Protected".into(),
        "provides" => return "Provides".into(),
        "recommends" => return "Recommends".into(),
        "replaces" => return "Replaces".into(),
        "restrictions" => return "Restrictions".into(),
        "rules-requires-root" => return "Rules-Requires-Root".into(),
        "section" => return "Section".into(),
        "sha1" => return "SHA1".into(),
        "sha256" => return "SHA256".into(),
        "size" => return "Size".into(),
        "source" => return "Source".into(),
        "standards-version" => return "Standards-Version".into(),
        "static-built-using" => return "Static-Built-Using".into(),
        "status" => return "Status".into(),
        "subarchitecture" => return "Subarchitecture".into(),
        "suggests" => return "Suggests".into(),
        "suite" => return "Suite".into(),
        "tag" => return "Tag".into(),
        "task" => return "Task".into(),
        "test-command" => return "Test-Command".into(),
        "tests" => return "Tests".into(),
        "tests-directory" => return "Tests-Directory".into(),
        "testsuite" => return "Testsuite".into(),
        "testsuite-triggers" => return "Testsuite-Triggers".into(),
        "timestamp" => return "Timestamp".into(),
        "triggers-awaited" => return "Triggers-Awaited".into(),
        "triggers-pending" => return "Triggers-Pending".into(),
        "uploaders" => return "Uploaders".into(),
        "upstream-contact" => return "Upstream-Contact".into(),
        "upstream-name" => return "Upstream-Name".into(),
        "urgency" => return "Urgency".into(),
        "valid-until" => return "Valid-Until".into(),
        "vcs-arch" => return "Vcs-Arch".into(),
        "vcs-browser" => return "Vcs-Browser".into(),
        "vcs-bzr" => return "Vcs-Bzr".into(),
        "vcs-cvs" => return "Vcs-Cvs".into(),
        "vcs-darcs" => return "Vcs-Darcs".into(),
        "vcs-git" => return "Vcs-Git".into(),
        "vcs-hg" => return "Vcs-Hg".into(),
        "vcs-mtn" => return "Vcs-Mtn".into(),
        "vcs-svn" => return "Vcs-Svn".into(),
        "vendor" => return "Vendor".into(),
        "vendor-url" => return "Vendor-Url".into(),
        "version" => return "Version".into(),
        _ => {}
    }
    // generic: ucfirst each '-'-separated segment of the lc name
    lower
        .split('-')
        .map(|seg| {
            let mut c = seg.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("-")
}

// ---------------------------------------------------------------------------
// control types / field order (Dpkg::Control::FieldsCore)
// ---------------------------------------------------------------------------

const CTRL_DSC: u32 = 1 << 10;
const CTRL_REPO_SRC: u32 = 1 << 20;

const SRC_VCS: &[&str] = &[
    "vcs-browser",
    "vcs-arch",
    "vcs-bzr",
    "vcs-cvs",
    "vcs-darcs",
    "vcs-git",
    "vcs-hg",
    "vcs-mtn",
    "vcs-svn",
];
const SRC_DEP: &[&str] = &[
    "build-depends",
    "build-depends-arch",
    "build-depends-indep",
    "build-conflicts",
    "build-conflicts-arch",
    "build-conflicts-indep",
];
const SRC_TEST: &[&str] = &["testsuite", "testsuite-triggers"];
const SRC_CHECKSUMS: &[&str] = &["checksums-md5", "checksums-sha1", "checksums-sha256"];

/// field_ordered_list() — canonical display names in output order.
fn ordered_names(ty: u32) -> Vec<String> {
    let mut v: Vec<&str> = Vec::new();
    if ty == CTRL_REPO_SRC {
        v.extend([
            "format",
            "package",
            "binary",
            "architecture",
            "version",
            "priority",
            "section",
            "origin",
            "maintainer",
            "uploaders",
            "homepage",
            "description",
            "standards-version",
        ]);
        v.extend(SRC_VCS);
        v.extend(SRC_TEST);
        v.extend(SRC_DEP);
        v.extend(["package-list", "directory"]);
        v.extend(SRC_CHECKSUMS);
        v.push("files");
    } else {
        // CTRL_DSC
        v.extend([
            "format",
            "source",
            "binary",
            "architecture",
            "version",
            "origin",
            "maintainer",
            "uploaders",
            "homepage",
            "description",
            "standards-version",
        ]);
        v.extend(SRC_VCS);
        v.extend(SRC_TEST);
        v.extend(SRC_DEP);
        v.push("package-list");
        v.extend(SRC_CHECKSUMS);
        v.push("files");
    }
    v.iter().map(|n| field_capitalize(n)).collect()
}

// ---------------------------------------------------------------------------
// HashCore::output
// ---------------------------------------------------------------------------

fn stanza_output(st: &Stanza) -> String {
    // keys %$self are canonical names; rank by out_order position
    // (case-insensitive compare is equivalent since both sides are the
    // same canonicalization), unordered fields sort by name cmp.
    let rank = |name: &str| -> Option<usize> { st.out_order.iter().position(|o| o == name) };
    let mut keys: Vec<&(String, String, Option<String>)> = st.fields.iter().collect();
    keys.retain(|(_, l, _)| !l.is_empty());
    keys.sort_by(|a, b| match (rank(&a.0), rank(&b.0)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.0.cmp(&b.0),
    });
    let mut out = String::new();
    for (name, _lc, value) in keys {
        // undef value: drop_empty regex warns then skips (HashCore.pm:382)
        let Some(value) = value else {
            perl_warn(
                "/usr/share/perl5/Dpkg/Control/HashCore.pm",
                382,
                "Use of uninitialized value $value in pattern match (m//)",
            );
            continue;
        };
        // drop_empty: skip whitespace-only values
        if !value.chars().any(|c| !c.is_whitespace()) {
            continue;
        }
        let mut lines = value.split('\n');
        let first = lines.next().unwrap_or("");
        let mut kv = format!("{name}:");
        if !first.is_empty() {
            kv.push(' ');
            kv.push_str(first);
        }
        kv.push('\n');
        for l in lines {
            let l = l.trim_end_matches(|c: char| c.is_whitespace());
            if l.is_empty() || l.chars().all(|c| c == '.') {
                kv.push_str(" .");
                kv.push_str(l);
                kv.push('\n');
            } else {
                kv.push(' ');
                kv.push_str(l);
                kv.push('\n');
            }
        }
        out.push_str(&kv);
    }
    out
}

// ---------------------------------------------------------------------------
// HashCore::parse — exact port (one stanza per call)
// ---------------------------------------------------------------------------

fn is_perl_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// perl split /\s*:\s*/, $_, 2 — returns (name, value).
/// For a line without a colon-match the whole line is the name.
fn split_field(line: &str) -> (String, Option<String>) {
    // find first ':' such that the char-run before it ends the name;
    // the match is: \s* ':' \s* — name = everything before the ws-run
    // immediately preceding the first colon... but \s* can also match
    // empty, so the leftmost match starts at the first ':' OR at the
    // whitespace run directly before it. Equivalent: take first ':',
    // name = preceding text with trailing perl-ws stripped, value =
    // following text with leading perl-ws stripped.
    match line.find(':') {
        Some(ci) => {
            let name = line[..ci].trim_end_matches(is_perl_ws).to_string();
            let value = line[ci + 1..].trim_start_matches(is_perl_ws).to_string();
            (name, Some(value))
        }
        None => (line.to_string(), None),
    }
}

fn parse_stanza(
    text: &str,
    desc: &str,
    allow_pgp: bool,
    prog: &str,
) -> Result<(Stanza, bool), Die> {
    let mut st = Stanza {
        allow_pgp,
        ..Stanza::default()
    };
    st.out_order = ordered_names(CTRL_DSC);
    let mut paraborder = true;
    let mut parabody = false;
    let mut cf: Option<String> = None; // lowercase canonical key
    let mut expect_pgp_sig = false;
    let mut is_pgp_signed = false;
    let mut line_no: u32 = 0;

    macro_rules! perr {
        ($msg:expr) => {
            return Err(error_die(
                prog,
                &format!("syntax error in {} at line {}: {}", desc, line_no, $msg),
            ))
        };
    }

    // perl <$fh> line iteration: lines() drops the terminator; a final
    // unterminated line is still yielded. $. counts every line read,
    // including lines consumed by PGP skipping.
    let iter = text.lines().peekable();
    let all: Vec<&str> = text.lines().collect();
    let mut pos = 0usize;
    drop(iter);

    macro_rules! read_line {
        () => {{
            let l = all.get(pos).copied();
            if l.is_some() {
                pos += 1;
                line_no += 1;
            }
            l.map(|s| s.to_string())
        }};
    }

    while let Some(raw) = read_line!() {
        // chomp removes only the input record separator (\n); \r stays
        // but is then removed by s/\s+$//. lines() already removed \n
        // (and \r\n — equivalent since \r is perl-\s anyway).
        let armor = raw.clone();
        let line = raw.trim_end_matches(is_perl_ws).to_string();

        if line.is_empty() && paraborder {
            continue;
        }
        let lead = line.chars().next().unwrap_or('\0');
        if lead == '#' {
            continue;
        }
        paraborder = false;

        let (name, value) = split_field(&line);
        if !name.is_empty() && name.chars().all(|c| !is_perl_ws(c)) {
            parabody = true;
            if lead == '-' {
                perr!("field cannot start with a hyphen");
            }
            let canon = field_capitalize(&name);
            let k = canon.to_lowercase();
            if st.index.contains_key(&k) {
                perr!(&format!("duplicate field {} found", name));
            }
            st.index.insert(k.clone(), st.fields.len());
            st.fields.push((canon, k.clone(), value));
            cf = Some(k);
        } else if line.starts_with(|c: char| is_perl_ws(c)) {
            // m/^\s(\s*\S.*)$/ — $1 = line[1..] when it contains \S
            let cont = &line[1..];
            if !cont.chars().any(|c| !is_perl_ws(c)) {
                // continuation regex fails → falls to later branches;
                // line is all-ws after first char — but line was
                // trim_end'd so this means single-ws line → empty case
                // already handled; treat as unknown format.
                perr!("line with unknown format (not field-colon-value)");
            }
            let cfk = match &cf {
                Some(k) => k.clone(),
                None => perr!("continued value line not in field"),
            };
            let mut cl = cont.to_string();
            if !cl.is_empty() && cl.chars().all(|c| c == '.') {
                cl = cl[1..].to_string();
            }
            st.append(&cfk, &cl);
        } else if line.is_empty()
            || (expect_pgp_sig
                && armor.trim_end_matches([' ', '\t', '\r']) == "-----BEGIN PGP SIGNATURE-----")
        {
            if expect_pgp_sig {
                // skip blank lines
                let mut found = false;
                let mut found_line = String::new();
                while let Some(l) = read_line!() {
                    if !l.trim().is_empty() {
                        found = true;
                        found_line = l.trim_end().to_string();
                        break;
                    }
                }
                if !found {
                    perr!("expected OpenPGP signature, found end of file after blank line");
                }
                if found_line != "-----BEGIN PGP SIGNATURE-----" {
                    perr!(&format!(
                        "expected OpenPGP signature, found something else '{}'",
                        found_line
                    ));
                }
                // skip signature body
                let mut closed = false;
                while let Some(l) = read_line!() {
                    if l.trim_end() == "-----END PGP SIGNATURE-----" {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    perr!("unfinished OpenPGP signature");
                }
                is_pgp_signed = true;
            }
            st.is_pgp_signed = is_pgp_signed;
            break; // stanza finished
        } else if armor.trim_end_matches([' ', '\t', '\r']) == "-----BEGIN PGP SIGNED MESSAGE-----"
        {
            expect_pgp_sig = true;
            if st.allow_pgp && !parabody {
                // skip OpenPGP headers until blank line
                while let Some(l) = read_line!() {
                    if l.trim().is_empty() {
                        break;
                    }
                }
            } else {
                perr!("OpenPGP signature not allowed here");
            }
        } else {
            perr!("line with unknown format (not field-colon-value)");
        }
    }

    if expect_pgp_sig && !is_pgp_signed {
        perr!("unfinished OpenPGP signature");
    }

    // perl: return defined($cf)
    Ok((st, cf.is_some()))
}

// ---------------------------------------------------------------------------
// Dpkg::Checksums
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Checksums {
    files: Vec<String>,
    sums: HashMap<String, HashMap<String, String>>,
    sizes: HashMap<String, u64>,
}

fn hex_lower(data: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(data.len() * 2);
    for &b in data {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 15) as usize] as char);
    }
    s
}

fn alg_digest(alg: &str, data: &[u8]) -> String {
    use sha2::Digest;
    match alg {
        "md5" => hex_lower(&md5::Md5::digest(data)),
        "sha1" => hex_lower(&sha1::Sha1::digest(data)),
        "sha256" => hex_lower(&sha2::Sha256::digest(data)),
        _ => String::new(),
    }
}

fn alg_regex_len(alg: &str) -> usize {
    match alg {
        "md5" => 32,
        "sha1" => 40,
        "sha256" => 64,
        _ => 0,
    }
}

/// checksums_get_list() = sort keys %CHECKSUMS → md5, sha1, sha256
fn checksums_get_list() -> [&'static str; 3] {
    ["md5", "sha1", "sha256"]
}

impl Checksums {
    /// add_from_file($file, key => $key)
    fn add_from_file(&mut self, path: &str, key: &str, prog: &str) -> Result<(), Die> {
        if !self.sizes.contains_key(key) {
            self.files.push(key.to_string());
        }
        // stat($file) for size — succeeds on directories too.
        let size = match std::fs::metadata(path) {
            Ok(m) => {
                LAST_ERRNO.store(0, Ordering::Relaxed);
                m.len()
            }
            Err(e) => {
                record_errno(&e);
                return Err(error_die(
                    prog,
                    &format!("cannot fstat file {}: {}", path, errno_string()),
                ));
            }
        };
        // open+addfile: a directory reads as empty content.
        let data = if std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
            Vec::new()
        } else {
            match std::fs::read(path) {
                Ok(d) => d,
                Err(e) => {
                    record_errno(&e);
                    return Err(error_die(
                        prog,
                        &format!("cannot open file {}: {}", path, errno_string()),
                    ));
                }
            }
        };
        if self.sizes.contains_key(key) && self.sizes[key] != size {
            return Err(error_die(
                prog,
                &format!(
                    "file {} has size {} instead of expected {}",
                    path, size, self.sizes[key]
                ),
            ));
        }
        self.sizes.insert(key.to_string(), size);
        for alg in checksums_get_list() {
            let newsum = alg_digest(alg, &data);
            if let Some(old) = self.sums.get(key).and_then(|m| m.get(alg)) {
                if old != &newsum {
                    return Err(error_die(
                        prog,
                        &format!(
                            "file {} has checksum {} instead of expected {} (algorithm {})",
                            path, newsum, old, alg
                        ),
                    ));
                }
            }
            self.sums
                .entry(key.to_string())
                .or_default()
                .insert(alg.to_string(), newsum);
        }
        Ok(())
    }

    /// add_from_string($alg, $fieldtext)
    fn add_from_string(&mut self, alg: &str, fieldtext: &str, prog: &str) -> Result<(), Die> {
        let alg = alg.to_lowercase();
        let hexlen = alg_regex_len(&alg);
        // split /\n */ — split on \n followed by zero+ spaces
        for checksum in fieldtext.split('\n') {
            // emulate split /\n */: each piece may start with spaces —
            // actually the split consumes "\n" + following spaces, so
            // pieces have no leading spaces after the first.
            let piece = checksum.trim_start_matches(' ');
            if piece.is_empty() {
                continue;
            }
            // m/^(hex{len})\s+(\d+)\s+(fname)$/ anchored
            let (sum, rest) = match split_ws(piece) {
                Some(x) => x,
                None => {
                    return Err(error_die(
                        prog,
                        &format!("invalid line in {} checksums string: {}", alg, piece),
                    ))
                }
            };
            let (size_s, file) = match split_ws2(rest) {
                Some(x) => x,
                None => {
                    return Err(error_die(
                        prog,
                        &format!("invalid line in {} checksums string: {}", alg, piece),
                    ))
                }
            };
            let ok_sum = sum.len() == hexlen
                && sum
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
            let ok_size = !size_s.is_empty() && size_s.chars().all(|c| c.is_ascii_digit());
            let ok_file = !file.is_empty()
                && file.chars().next().unwrap().is_ascii_alphanumeric()
                && file
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-+:.,=_~".contains(c));
            // file must be the ENTIRE remainder (regex $ anchor) —
            // split_ws2 returns rest which may contain spaces → invalid
            if !ok_sum || !ok_size || !ok_file || file.contains(char::is_whitespace) {
                return Err(error_die(
                    prog,
                    &format!("invalid line in {} checksums string: {}", alg, piece),
                ));
            }
            let size: u64 = size_s.parse().unwrap_or(u64::MAX);
            if let Some(old) = self.sums.get(file).and_then(|m| m.get(&alg)) {
                if old != sum {
                    return Err(error_die(
                        prog,
                        &format!(
                            "conflicting checksums '{}' and '{}' for file '{}'",
                            old, sum, file
                        ),
                    ));
                }
            }
            if let Some(&oldsz) = self.sizes.get(file) {
                if oldsz != size {
                    return Err(error_die(
                        prog,
                        &format!(
                            "conflicting file sizes '{}' and '{}' for file '{}'",
                            oldsz, size, file
                        ),
                    ));
                }
            }
            if !self.sizes.contains_key(file) {
                self.files.push(file.to_string());
            }
            self.sums
                .entry(file.to_string())
                .or_default()
                .insert(alg.clone(), sum.to_string());
            self.sizes.insert(file.to_string(), size);
        }
        Ok(())
    }

    /// add_from_control($control, use_files_for_md5 => 1)
    fn add_from_control(&mut self, fields: &Stanza, prog: &str) -> Result<(), Die> {
        for alg in checksums_get_list() {
            let fname = if alg == "md5" {
                "Files".to_string()
            } else {
                format!("Checksums-{}", alg[..1].to_uppercase() + &alg[1..])
            };
            if fields.exists(&fname) {
                let val = fields.get(&fname).unwrap_or("").to_string();
                self.add_from_string(alg, &val, prog)?;
            }
        }
        Ok(())
    }

    fn export_to_string(&self, alg: &str) -> String {
        let mut res = String::new();
        for file in &self.files {
            let sum = self.sums.get(file).and_then(|m| m.get(alg));
            let size = self.sizes.get(file);
            if let (Some(s), Some(sz)) = (sum, size) {
                res.push_str(&format!("\n{} {} {}", s, sz, file));
            }
        }
        res
    }

    /// export_to_control($control, use_files_for_md5 => 1)
    fn export_to_control(&self, fields: &mut Stanza) {
        for alg in checksums_get_list() {
            let fname = if alg == "md5" {
                "Files".to_string()
            } else {
                format!("Checksums-{}", alg[..1].to_uppercase() + &alg[1..])
            };
            fields.set(&fname, Some(self.export_to_string(alg)));
        }
    }
}

/// split on first perl-\s+ run → (token, rest-after-ws)
fn split_ws(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !is_perl_ws(bytes[i] as char) {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let first = &s[..i];
    while i < bytes.len() && is_perl_ws(bytes[i] as char) {
        i += 1;
    }
    Some((first, &s[i..]))
}

/// like split_ws but requires a second token boundary: returns
/// (token1, token2-and-rest)? We need (size, file) where file is the
/// remainder — perl regex captures (\d+) then \s+ then (fname)$ so
/// file = everything after second ws-run, must contain no ws.
fn split_ws2(s: &str) -> Option<(&str, &str)> {
    split_ws(s)
}

// ---------------------------------------------------------------------------
// compression-aware file reading (Dpkg::Compression::FileHandle)
// ---------------------------------------------------------------------------

fn compression_program(file: &str) -> Option<&'static str> {
    if file.ends_with(".gz") {
        Some("gzip")
    } else if file.ends_with(".bz2") {
        Some("bzip2")
    } else if file.ends_with(".xz") {
        Some("xz")
    } else if file.ends_with(".lzma") {
        Some("lzma")
    } else {
        None
    }
}

/// Read a possibly-compressed file (FileHandle->new + readline).
fn read_compressed(path: &str, prog: &str) -> Result<String, Die> {
    use std::io::Read;
    if let Some(cmd) = compression_program(path) {
        let mut child = std::process::Command::new(cmd)
            .arg("-dc")
            .arg(path)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| {
                record_errno(&e);
                error_die(prog, &format!("cannot read {}: {}", path, errno_string()))
            })?;
        let mut buf = Vec::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut buf)
            .map_err(|e| {
                record_errno(&e);
                error_die(prog, &format!("cannot read {}: {}", path, errno_string()))
            })?;
        // Interface::Storable::load closes the handle after parse and
        // checks decompressor status — approximated: wait and ignore
        // status here (parse errors take precedence anyway).
        let _ = child.wait();
        Ok(String::from_utf8_lossy(&buf).to_string())
    } else {
        // perl open()+readline on a directory succeeds and yields
        // nothing (read(2) fails EISDIR internally) — treat as empty.
        if std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
            LAST_ERRNO.store(0, Ordering::Relaxed);
            return Ok(String::new());
        }
        match std::fs::read(path) {
            Ok(b) => {
                LAST_ERRNO.store(0, Ordering::Relaxed);
                Ok(String::from_utf8_lossy(&b).to_string())
            }
            Err(e) => {
                record_errno(&e);
                Err(error_die(
                    prog,
                    &format!("cannot read {}: {}", path, errno_string()),
                ))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// override files
// ---------------------------------------------------------------------------

const O_PRIORITY: usize = 0;
const O_SECTION: usize = 1;
const O_MAINT_TO: usize = 3;

/// %override entry: [priority?, section?, maint_from?, maint_to?]
/// Elements are Option<String>; maint_from is a Vec wrapped in Option.
#[derive(Default, Clone)]
struct OvrEntry {
    cells: [Option<String>; 4],
    maint_from: Option<Vec<String>>,
}

impl OvrEntry {
    fn section(&self) -> Option<&str> {
        self.cells[O_SECTION].as_deref()
    }
    fn maint_to(&self) -> Option<&str> {
        self.cells[O_MAINT_TO].as_deref()
    }
}

type OverrideMap = HashMap<String, OvrEntry>;

fn prio_rank(p: &str) -> Option<u32> {
    match p {
        "extra" => Some(1),
        "optional" => Some(2),
        "standard" => Some(3),
        "important" => Some(4),
        "required" => Some(5),
        _ => None,
    }
}

/// perl split ' ', $_, 4 — awk-style; LIMIT keeps remainder in last field.
fn perl_split_space(s: &str, limit: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n && is_perl_ws(chars[i]) {
        i += 1;
    }
    while i < n && out.len() + 1 < limit {
        let start = i;
        while i < n && !is_perl_ws(chars[i]) {
            i += 1;
        }
        out.push(chars[start..i].iter().collect());
        while i < n && is_perl_ws(chars[i]) {
            i += 1;
        }
    }
    if i < n {
        out.push(chars[i..].iter().collect());
    }
    out
}

fn load_override(file: &str, prog: &str) -> Result<OverrideMap, Die> {
    let text = read_compressed(file, prog)?;
    let mut map = OverrideMap::new();
    let mut line_no = 0u32;
    for raw in text.lines() {
        line_no += 1;
        let line = raw.split('#').next().unwrap_or("");
        let line = line.trim_end_matches(is_perl_ws);
        if line.trim().is_empty() {
            continue;
        }
        // s/\s+$// already applied; blank check was on s/#.*// result
        // before trailing-ws strip — equivalent here.
        let data = perl_split_space(line, 4);
        if !(data.len() == 3 || data.len() == 4) {
            warning_msg(
                prog,
                &format!(
                    "invalid override entry at line {} ({} fields)",
                    line_no,
                    data.len()
                ),
            );
            continue;
        }
        let (package, priority, section) = (data[0].clone(), data[1].clone(), data[2].clone());
        let maintainer = data.get(3).cloned();
        if map.contains_key(&package) {
            warning_msg(
                prog,
                &format!(
                    "ignoring duplicate override entry for {} at line {}",
                    package, line_no
                ),
            );
            continue;
        }
        if prio_rank(&priority).is_none() {
            warning_msg(
                prog,
                &format!(
                    "ignoring override entry for {}, invalid priority {}",
                    package, priority
                ),
            );
            continue;
        }
        let mut e = OvrEntry::default();
        e.cells[O_PRIORITY] = Some(priority);
        e.cells[O_SECTION] = Some(section);
        if let Some(m) = maintainer {
            // /^(.*\S)\s*=>\s*(.*)$/
            if let Some(arrow) = find_arrow(&m) {
                let lhs_full = &m[..arrow];
                let rhs = m[arrow + 2..].to_string();
                // $1 = lhs with trailing ws before => stripped by \s*
                let lhs = lhs_full.trim_end_matches(is_perl_ws).to_string();
                // require lhs ends with \S — i.e. non-empty after rtrim
                if lhs.chars().last().map(|c| !is_perl_ws(c)).unwrap_or(false) {
                    e.cells[O_MAINT_TO] = Some(rhs);
                    e.maint_from = Some(
                        lhs.split("//")
                            .map(|p| p.trim_matches(is_perl_ws).to_string())
                            .collect(),
                    );
                } else {
                    e.cells[O_MAINT_TO] = Some(m);
                }
            } else {
                e.cells[O_MAINT_TO] = Some(m);
            }
        }
        map.insert(package, e);
    }
    Ok(map)
}

/// find "=>" position for the maintainer regex (first occurrence).
fn find_arrow(s: &str) -> Option<usize> {
    s.find("=>")
}

/// load_src_override($user_file, $regular_file)
fn load_src_override(
    user_file: Option<&str>,
    regular_file: Option<&str>,
    prog: &str,
) -> Result<OverrideMap, Die> {
    let file: Option<String> = if let Some(u) = user_file {
        Some(u.to_string())
    } else if let Some(r) = regular_file {
        // derive .src name, compression-aware
        let comp_ext = if r.ends_with(".gz") {
            Some(".gz")
        } else if r.ends_with(".bz2") {
            Some(".bz2")
        } else if r.ends_with(".xz") {
            Some(".xz")
        } else if r.ends_with(".lzma") {
            Some(".lzma")
        } else {
            None
        };
        let derived = if let Some(ext) = comp_ext {
            let base = &r[..r.len() - ext.len()];
            format!("{}.src{}", base, ext)
        } else {
            format!("{}.src", r)
        };
        if !std::path::Path::new(&derived).exists() {
            return Ok(OverrideMap::new()); // return unless -e $file
        }
        Some(derived)
    } else {
        None
    };
    let Some(file) = file else {
        return Ok(OverrideMap::new());
    };

    let text = read_compressed(&file, prog)?;
    let mut map = OverrideMap::new();
    let mut line_no = 0u32;
    for raw in text.lines() {
        line_no += 1;
        let line = raw.split('#').next().unwrap_or("");
        let line = line.trim_end_matches(is_perl_ws);
        if line.trim().is_empty() {
            continue;
        }
        let data = perl_split_space(line, usize::MAX);
        if data.len() != 2 {
            warning_msg(
                prog,
                &format!(
                    "invalid source override entry at line {} ({} fields)",
                    line_no,
                    data.len()
                ),
            );
            continue;
        }
        let (package, section) = (data[0].clone(), data[1].clone());
        let key = format!("source/{}", package);
        if map.contains_key(&key) {
            warning_msg(
                prog,
                &format!(
                    "ignoring duplicate source override entry for {} at line {}",
                    package, line_no
                ),
            );
            continue;
        }
        let mut e = OvrEntry::default();
        e.cells[O_SECTION] = Some(section);
        map.insert(key, e);
    }
    Ok(map)
}

/// load_override_extra($file)
fn load_override_extra(
    file: &str,
    prog: &str,
) -> Result<HashMap<String, HashMap<String, String>>, Die> {
    let text = read_compressed(file, prog)?;
    let mut map: HashMap<String, HashMap<String, String>> = HashMap::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("");
        let line = line.trim_end_matches(is_perl_ws);
        if line.is_empty() {
            continue;
        }
        // split /\s+/, $_, 3 — leading ws dropped, limit keeps rest
        let t = line.trim_start_matches(is_perl_ws);
        let (p, rest1) = match split_ws(t) {
            Some(x) => x,
            None => (t, ""),
        };
        let rest1 = rest1.trim_start_matches(is_perl_ws);
        let (field, rest2) = match split_ws(rest1) {
            Some(x) => x,
            None => (rest1, ""),
        };
        let value = rest2.trim_start_matches(is_perl_ws).to_string();
        if p.is_empty() {
            continue;
        }
        map.entry(p.to_string())
            .or_default()
            .insert(field.to_string(), value);
    }
    Ok(map)
}

// ---------------------------------------------------------------------------
// File::Find walk — faithful port of _find_dir_symlnk used with
// follow=>1, follow_skip=>2 (full_check on).
//
// Semantics replicated:
//  - directories are pushed on a stack and visited in LIFO order
//    (reverse readdir order); files/other entries call wanted() inline
//    in readdir order.
//  - Follow_SymLink resolves symlink chains; every encountered inode
//    (link or final target) is counted in a global seen-map; a second
//    encounter returns "undef" → wanted() fires with the name but the
//    entry is NOT descended into.
//  - wanted() fires for directory entries when popped (before scanning)
//    and for non-dir/seen entries during the parent scan.
// ---------------------------------------------------------------------------

struct FindState {
    /// (st_dev, st_ino) -> encounter count (SLnkSeen, shared map)
    seen: HashMap<(u64, u64), u32>,
}

fn inode_key(md: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (md.dev(), md.ino())
}

/// Lexically normalize a path: resolve "." and ".." components.
fn normalize_path(p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let absolute = p.starts_with('/');
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.last().map(|x| *x != "..").unwrap_or(false) {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            _ => parts.push(c),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{}", joined)
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

/// Follow_SymLink: returns Some(resolved_path) or None (undef → the
/// caller still calls wanted() but does not descend).
enum Follow {
    Resolved(String),
    Unresolvable, // undef: seen-before or dangling mid-chain
}

fn follow_symlink(path: &str, st: &mut FindState) -> Follow {
    let mut cur = path.to_string();
    loop {
        let md = match std::fs::symlink_metadata(&cur) {
            Ok(m) => m,
            Err(_) => return Follow::Unresolvable,
        };
        let key = inode_key(&md);
        let cnt = st.seen.entry(key).or_insert(0);
        let old = *cnt;
        *cnt += 1;
        if old >= 1 {
            // second encounter → follow_skip>=2 → return undef
            return Follow::Unresolvable;
        }
        if md.file_type().is_symlink() {
            let target = match std::fs::read_link(&cur) {
                Ok(t) => t.to_string_lossy().to_string(),
                Err(_) => return Follow::Unresolvable,
            };
            cur = if target.starts_with('/') {
                normalize_path(&target)
            } else {
                let parent = match cur.rfind('/') {
                    Some(i) => &cur[..i],
                    None => ".",
                };
                normalize_path(&format!(
                    "{}/{}",
                    if parent.is_empty() { "." } else { parent },
                    target
                ))
            };
            continue;
        }
        return Follow::Resolved(cur);
    }
}

struct StackEntry {
    /// File::Find::name (display path)
    name: String,
    /// resolved absolute-ish path used for reading
    resolved: String,
    /// top-level dir: wanted() fires with $_ = "." (never matches)
    is_top: bool,
}

fn find_dsc(dir: &str, out: &mut Vec<String>, st: &mut FindState) {
    // Proc_Top_Item: top_item trailing-slash stripped unless root
    // ("" stays "", "/" stays "/").
    // top_item trailing-slash strip: exactly one '/' is removed
    // ("tree//" -> "tree/", "tree/" -> "tree").
    let top = if dir == "/" {
        "/".to_string()
    } else {
        let mut t = dir;
        if t.len() > 1 && t.ends_with('/') {
            t = &t[..t.len() - 1];
        }
        t.to_string()
    };
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    // abs_dir/abs_name for the top item: literal cwd join, no
    // normalization (".." survives into $File::Find::name).
    let abs_top = if top.starts_with('/') {
        top.clone()
    } else if top == "." || top.is_empty() {
        cwd.clone()
    } else {
        format!("{}/{}", cwd, top)
    };

    // A top-level symlink is resolved by File::Find::follow: a link
    // to a directory is skipped entirely; a link to a file yields the
    // RESOLVED path as $File::Find::name; a dangling link is skipped.
    let top_is_symlink = std::fs::symlink_metadata(&abs_top)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if top_is_symlink {
        match follow_symlink(&abs_top, st) {
            Follow::Resolved(r) => {
                if std::fs::metadata(&r).map(|m| m.is_dir()).unwrap_or(false) {
                    return; // symlink -> dir top: skipped entirely
                }
                // symlink -> file: name = resolved path
                let (dir_part, file_part) = match r.rfind('/') {
                    Some(i) => (&r[..=i], &r[i + 1..]),
                    None => ("", r.as_str()),
                };
                let chdir_ok = dir_part.is_empty()
                    || dir_part == "/"
                    || std::fs::metadata(dir_part)
                        .map(|m| m.is_dir())
                        .unwrap_or(false);
                if !chdir_ok {
                    return;
                }
                wanted_entry(&r, file_part, out);
            }
            _ => return, // dangling/unresolvable top symlink: skipped
        }
        return;
    }

    // Directory tops keep the arg-relative names; non-directory tops
    // get the absolute name.  Determine dir-ness on the literal path
    // (the OS resolves "."/".." for us).
    let is_dir_top = std::fs::metadata(&abs_top)
        .map(|m| m.is_dir())
        .unwrap_or(false);

    if !is_dir_top {
        // Non-directory top: File::Find fileparses abs_top, chdirs to
        // the parent dir, warns+skips on failure, else wanted() fires
        // with $_ = basename.
        let (dir_part, file_part) = match abs_top.rfind('/') {
            Some(i) => (&abs_top[..=i], &abs_top[i + 1..]),
            None => ("", abs_top.as_str()),
        };
        // emulate chdir(dir_part): ENOTDIR/EACCES/ENOENT all possible
        let chdir_ok = if dir_part.is_empty() || dir_part == "/" {
            true
        } else {
            // metadata fails with ENOTDIR when a path component is a
            // non-directory; also require it to be a directory.
            match std::fs::metadata(dir_part) {
                Ok(m) => m.is_dir(),
                Err(_) => false,
            }
        };
        if !chdir_ok {
            let e = std::fs::metadata(dir_part).err();
            let msg = match e {
                Some(ref e) if e.raw_os_error() == Some(20) => "Not a directory".to_string(),
                Some(ref e) => errno_string_of(e),
                None => "Not a directory".to_string(),
            };
            eprintln!(
                "Couldn't chdir {}: {}\n at /usr/bin/dpkg-scansources line 307.",
                dir_part, msg
            );
            return;
        }
        wanted_entry(&abs_top, file_part, out);
        return;
    }

    // Directory top: $_ = "." for the top itself → the .dsc regex can
    // never match, so wanted() is a no-op for it.  Children use their
    // basename.
    // Record the top dir's inode so follow_skip dedupes entries
    // resolving back to it (e.g. self-referential symlinks).
    if let Ok(md) = std::fs::metadata(&abs_top) {
        let key = inode_key(&md);
        st.seen.insert(key, 1);
    }
    let mut stack = vec![StackEntry {
        name: top.clone(),
        resolved: abs_top.clone(),
        is_top: true,
    }];
    while let Some(se) = stack.pop() {
        // wanted() for a directory fires when it is popped, before
        // its children are scanned.  $_ is the basename — except for
        // the top-level dir where it is ".".
        if !se.is_top {
            wanted_entry(&se.name, basename_of(&se.name), out);
        }
        scan_entries(&se, &mut stack, st, out);
    }
}

fn basename_of(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// wanted(): push $File::Find::name when $_ (= basename, or "." for a
/// top-level dir) matches /\.dsc$/.
fn wanted_entry(name: &str, underscore: &str, out: &mut Vec<String>) {
    if underscore.ends_with(".dsc") {
        out.push(name.to_string());
    }
}

fn scan_entries(
    se: &StackEntry,
    stack: &mut Vec<StackEntry>,
    st: &mut FindState,
    out: &mut Vec<String>,
) {
    let rd = match std::fs::read_dir(&se.resolved) {
        Ok(r) => r,
        Err(_) => return, // "Can't opendir" warning suppressed parity-wise
    };
    // File::Find scans readdir entries in order: wanted() fires on
    // every entry (files AND dirs, matched on $_ = basename); dir
    // entries are pushed onto the stack in readdir order and popped
    // LIFO — so sibling dirs are visited in REVERSE readdir order,
    // each depth-first.
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        let fn_name = e.file_name().to_string_lossy().to_string();
        // $name = $dir_name . '/' . $fn — the join always inserts '/'
        // (so "tree/" yields "tree//pkg"), except at the filesystem
        // root where dir_pref is "/" with no extra slash.
        let child_name = if se.name == "/" {
            format!("/{}", fn_name)
        } else {
            format!("{}/{}", se.name, fn_name)
        };
        let child_resolved = format!("{}/{}", se.resolved.trim_end_matches('/'), fn_name);
        match follow_symlink(&child_resolved, st) {
            Follow::Unresolvable => {
                // undef → wanted() fires with the unresolved name,
                // no descent
                wanted_entry(&child_name, &fn_name, out);
            }
            Follow::Resolved(r) => {
                let is_dir = std::fs::metadata(&r).map(|m| m.is_dir()).unwrap_or(false);
                if is_dir {
                    subdirs.push(StackEntry {
                        name: child_name,
                        resolved: r,
                        is_top: false,
                    });
                } else {
                    wanted_entry(&child_name, &fn_name, out);
                }
            }
        }
    }
    for sd in subdirs {
        stack.push(sd);
    }
}

// ---------------------------------------------------------------------------
// process_dsc
// ---------------------------------------------------------------------------

fn process_dsc(
    prefix: &str,
    file: &str,
    override_map: &OverrideMap,
    extra_override: &HashMap<String, HashMap<String, String>>,
    prog: &str,
) -> Result<Stanza, Die> {
    // my $basename = $file; $dir = ($basename =~ s{^(.*)/}{});
    // $dir = "$prefix$dir"; s{/+$}{}; '.' if ''.
    let mut dir = match file.rfind('/') {
        Some(i) => format!("{}{}", prefix, &file[..i]),
        None => prefix.to_string(),
    };
    while dir.ends_with('/') {
        dir.pop();
    }
    if dir.is_empty() {
        dir = ".".to_string();
    }

    // $fields->load($file) — parse as CTRL_DSC then switch to
    // CTRL_REPO_SRC options.
    let data = read_compressed(file, prog)?;
    let (mut fields, _seen) = parse_stanza(&data, file, true, prog)?;
    // HashCore::load checks close($fh): on a directory the perl
    // filehandle close fails EISDIR -> syserr 'cannot close'.
    if compression_program(file).is_none()
        && std::fs::metadata(file).map(|m| m.is_dir()).unwrap_or(false)
    {
        return Err(error_die(
            prog,
            &format!("cannot close {}: Is a directory", file),
        ));
    }
    // $fields->set_options(type => CTRL_REPO_SRC)
    fields.out_order = ordered_names(CTRL_REPO_SRC);

    // Get checksums; key => $basename (dir stripped by the s{} above)
    let basename = file.rsplit('/').next().unwrap_or(file);
    let mut checksums = Checksums::default();
    checksums.add_from_file(file, basename, prog)?;
    checksums.add_from_control(&fields, prog)?;

    let source = fields.get("Source").map(str::to_string);
    let binary: Vec<String> = perl_split_comma(fields.get("Binary").unwrap_or(""));
    if binary.is_empty() {
        return Err(error_die(
            prog,
            &format!("no binary packages specified in {}", file),
        ));
    }

    // Rename the source field to package (undef stays undef).
    fields.set("Package", source.clone());
    fields.delete("Source");

    // The priority for the source package is the highest priority of the
    // binary packages it produces.
    let prio_of = |b: &str| -> u32 {
        override_map
            .get(b)
            .and_then(|e| e.cells[O_PRIORITY].as_deref())
            .and_then(prio_rank)
            .unwrap_or(0)
    };
    let mut best: Option<(&String, u32)> = None;
    for b in &binary {
        let r = prio_of(b);
        match &best {
            Some((_, br)) if *br > r => {}
            _ => best = Some((b, r)),
        }
    }
    if let Some((b, _)) = best {
        if let Some(e) = override_map.get(b) {
            if let Some(p) = &e.cells[O_PRIORITY] {
                fields.set("Priority", Some(p.clone()));
            }
        }
    }

    // Section: source/ override first, then plain source override.
    // With undef $source perl warns at line 249 (concat + hash element).
    let section_override = match &source {
        Some(src) => override_map
            .get(&format!("source/{}", src))
            .or_else(|| override_map.get(src)),
        None => {
            perl_warn(
                "/usr/bin/dpkg-scansources",
                249,
                "Use of uninitialized value $source in concatenation (.) or string",
            );
            match override_map.get("source/") {
                Some(e) => Some(e),
                None => {
                    perl_warn(
                        "/usr/bin/dpkg-scansources",
                        249,
                        "Use of uninitialized value $source in hash element",
                    );
                    override_map.get("")
                }
            }
        }
    };
    if let Some(s) = section_override.and_then(|e| e.section()) {
        fields.set("Section", Some(s.to_string()));
    }

    // Maintainer: override of FIRST binary. `any { Maintainer eq $_ }`
    // warns per comparison while Maintainer is undef (line 259).
    if let Some(mo) = override_map.get(&binary[0]) {
        if let Some(to) = mo.maint_to() {
            let maint = fields.get("Maintainer").map(str::to_string);
            let applies = match &mo.maint_from {
                None => true,
                Some(froms) => {
                    let mut hit = false;
                    for f in froms {
                        match &maint {
                            Some(m) => {
                                if m == f {
                                    hit = true;
                                    break;
                                }
                            }
                            None => perl_warn(
                                "/usr/bin/dpkg-scansources",
                                259,
                                "Use of uninitialized value in string eq",
                            ),
                        }
                    }
                    hit
                }
            };
            if applies {
                fields.set("Maintainer", Some(to.to_string()));
            }
        }
    }

    // Extra override keyed by source name; `exists` warns on undef
    // (line 267) then looks up the "" key.
    let extra_map = match &source {
        Some(src) => extra_override.get(src),
        None => {
            perl_warn(
                "/usr/bin/dpkg-scansources",
                267,
                "Use of uninitialized value $source in exists",
            );
            extra_override.get("")
        }
    };
    if let Some(extra) = extra_map {
        for (f, v) in extra {
            fields.set(f, Some(v.clone()));
        }
    }

    fields.set("Directory", Some(dir));
    checksums.export_to_control(&mut fields);

    Ok(fields)
}

/// perl sort { $a->{Package}.$a->{Version} cmp $b->{...} }.
///
/// The final order is that of any stable sort by the same key, so when
/// every Package/Version is defined a plain stable sort suffices.  When
/// some are undef, perl emits "uninitialized value" warnings whose
/// count/order depends on the exact mergesort comparison sequence
/// (pp_sort.c dynprep + galloping merge).  Replicating that sequence in
/// Rust is impractical, so for that case we hand the keys to perl —
/// the same interpreter upstream runs on — whose sort emits the
/// warnings itself; we mirror its text via warn() with a trailing
/// newline (no location appended).
fn sort_sources(sources: &mut Vec<Stanza>) {
    let needs_perl = sources
        .iter()
        .any(|s| s.get("Package").is_none() || s.get("Version").is_none());
    if !needs_perl {
        sources.sort_by(|a, b| {
            let ka = format!(
                "{}{}",
                a.get("Package").unwrap_or(""),
                a.get("Version").unwrap_or("")
            );
            let kb = format!(
                "{}{}",
                b.get("Package").unwrap_or(""),
                b.get("Version").unwrap_or("")
            );
            ka.cmp(&kb)
        });
        return;
    }
    if let Some(order) = perl_sort_order(sources) {
        let old = std::mem::take(sources);
        *sources = order.into_iter().map(|i| old[i].clone()).collect();
    } else {
        // perl unavailable: stable sort, warnings lost (degraded)
        sources.sort_by(|a, b| {
            let ka = format!(
                "{}{}",
                a.get("Package").unwrap_or(""),
                a.get("Version").unwrap_or("")
            );
            let kb = format!(
                "{}{}",
                b.get("Package").unwrap_or(""),
                b.get("Version").unwrap_or("")
            );
            ka.cmp(&kb)
        });
    }
}

/// Serialize (Package, Version) key pairs for perl: each line is
/// `<pflag><phex> <vflag><vhex>` where flag 'd' = defined (hex bytes),
/// 'u' = undef.
fn perl_sort_order(sources: &[Stanza]) -> Option<Vec<usize>> {
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }
    let mut input = String::new();
    for s in sources {
        for name in ["Package", "Version"] {
            match s.get(name) {
                Some(v) => input.push_str(&format!("d{} ", hex(v.as_bytes()))),
                None => input.push_str("u "),
            }
        }
        input.pop();
        input.push('\n');
    }
    // The comparator mirrors `$a->{Package} . $a->{Version} cmp
    // $b->{Package} . $b->{Version}`: per side, Package then Version;
    // left side then right side.  undef operands produce the exact
    // upstream warning text via warn() (trailing \n suppresses the
    // "at -e line N" suffix).
    let script = r#"my @items;
while (my $l = <STDIN>) {
    chomp $l;
    my ($pt, $vt) = split / /, $l;
    my $p = $pt =~ /^d([0-9a-f]*)$/ ? pack('H*', $1) : undef;
    my $v = $vt =~ /^d([0-9a-f]*)$/ ? pack('H*', $1) : undef;
    push @items, [$p, $v];
}
my @ord = sort {
    my ($ka, $kb) = ('', '');
    for my $side ([ $a, \$ka ], [ $b, \$kb ]) {
        my ($e, $k) = @$side;
        for my $i (0, 1) {
            if (defined $e->[$i]) { $$k .= $e->[$i]; }
            else { warn "Use of uninitialized value in concatenation (.) or string at /usr/bin/dpkg-scansources line 322.\n"; }
        }
    }
    $ka cmp $kb;
} @items;
print join(',', @ord), "\n";
"#;
    let mut child = std::process::Command::new("perl")
        .arg("-e")
        .arg(script)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .ok()?;
    {
        use std::io::Write;
        child.stdin.as_mut()?.write_all(input.as_bytes()).ok()?;
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .split(',')
        .map(|t| t.parse::<usize>().ok())
        .collect::<Option<Vec<usize>>>()
}

fn perl_split_comma(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let n = b.len();
    let mut fields: Vec<String> = Vec::new();
    let mut prev = 0usize; // end of previous match
    let mut i = 0usize;
    while i < n {
        if b[i] == b',' {
            // match = \s* ',' \s* — extend over ws both sides
            let mut ms = i;
            while ms > prev && is_perl_ws(b[ms - 1] as char) {
                ms -= 1;
            }
            let mut me = i + 1;
            while me < n && is_perl_ws(b[me] as char) {
                me += 1;
            }
            fields.push(s[prev..ms].to_string());
            prev = me;
            i = me;
        } else {
            i += 1;
        }
    }
    fields.push(s[prev..].to_string());
    while fields.last().map(|x| x.is_empty()).unwrap_or(false) {
        fields.pop();
    }
    fields
}

// ---------------------------------------------------------------------------
// getopt — Getopt::Long :config posix_default bundling_values no_ignorecase
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Opts {
    debug: bool,
    no_sort: bool,
    src_override: Option<String>,
    extra_override_file: Option<String>,
    operands: Vec<String>,
}

/// Getopt::Long errors print an extra blank line before "Use --help"
/// (the warn message itself ends with a newline).
fn usageerr_getopt(prog: &str, msg: &str) -> ! {
    ensure_report_mode();
    let _ = writeln!(std::io::stderr(), "{}", report_line(prog, "error", msg));
    let _ = writeln!(std::io::stderr());
    let _ = writeln!(std::io::stderr());
    let _ = writeln!(
        std::io::stderr(),
        "Use --help for program usage information."
    );
    std::process::exit(2);
}

fn getopt(args: &[String], prog: &str) -> Opts {
    let mut o = Opts::default();
    let mut i = 0usize;
    // require_order (posix_default): first non-option stops parsing
    while i < args.len() {
        let a = &args[i];
        if !a.starts_with('-') || a == "-" {
            o.operands.extend(args[i..].iter().cloned());
            break;
        }
        if a == "--" {
            o.operands.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (name, inline) = match long.find('=') {
                Some(p) => (&long[..p], Some(long[p + 1..].to_string())),
                None => (long, None),
            };
            // single-character "long" options resolve to short options
            // (--s == -s, --? == -?).
            if name.chars().count() == 1 {
                let c = name.chars().next().unwrap();
                short_opt(&mut o, c, inline, args, &mut i, prog);
                i += 1;
                continue;
            }
            // exact case-sensitive long match, no abbreviation
            match name {
                "debug" | "nodebug" | "no-sort" => {
                    if inline.is_some() {
                        usageerr_getopt(
                            prog,
                            &format!("Option {} does not take an argument", name),
                        );
                    }
                    match name {
                        "debug" => o.debug = true,
                        "nodebug" => o.debug = false,
                        _ => o.no_sort = true,
                    }
                }
                "help" => {
                    if inline.is_some() {
                        usageerr_getopt(prog, "Option help does not take an argument");
                    }
                    print_usage(std::io::stdout());
                    std::process::exit(0);
                }
                "version" => {
                    if inline.is_some() {
                        usageerr_getopt(prog, "Option version does not take an argument");
                    }
                    println!("Debian {} version 1.22.6.", prog);
                    std::process::exit(0);
                }
                "source-override" | "extra-override" => {
                    let val = take_long_val(name, inline, args, &mut i, prog);
                    if name == "source-override" {
                        o.src_override = Some(val);
                    } else {
                        o.extra_override_file = Some(val);
                    }
                }
                _ => usageerr_getopt(prog, &format!("Unknown option: {}", name)),
            }
        } else {
            // short option bundle
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0usize;
            while j < chars.len() {
                let c = chars[j];
                let rest: String = chars[j + 1..].iter().collect();
                match c {
                    'n' | '?' => {
                        if !rest.is_empty() {
                            usageerr_getopt(
                                prog,
                                &format!("Option {} does not take an argument", c),
                            );
                        }
                        if c == 'n' {
                            o.no_sort = true;
                        } else {
                            print_usage(std::io::stdout());
                            std::process::exit(0);
                        }
                    }
                    's' | 'e' => {
                        let val = if !rest.is_empty() {
                            rest
                        } else {
                            i += 1;
                            if i >= args.len() {
                                usageerr_getopt(
                                    prog,
                                    &format!("Option {} requires an argument", c),
                                );
                            }
                            args[i].clone()
                        };
                        if c == 's' {
                            o.src_override = Some(val);
                        } else {
                            o.extra_override_file = Some(val);
                        }
                        break;
                    }
                    _ => usageerr_getopt(prog, &format!("Unknown option: {}", c)),
                }
                j += 1;
            }
        }
        i += 1;
    }
    o
}

fn take_long_val(
    name: &str,
    inline: Option<String>,
    args: &[String],
    i: &mut usize,
    prog: &str,
) -> String {
    match inline {
        Some(v) if !v.is_empty() => v,
        _ => {
            *i += 1;
            if *i >= args.len() {
                usageerr_getopt(prog, &format!("Option {} requires an argument", name));
            }
            args[*i].clone()
        }
    }
}

/// Single-char "long" option → short option semantics.
fn short_opt(
    o: &mut Opts,
    c: char,
    inline: Option<String>,
    args: &[String],
    i: &mut usize,
    prog: &str,
) {
    match c {
        'n' | '?' => {
            if inline.is_some() {
                usageerr_getopt(prog, &format!("Option {} does not take an argument", c));
            }
            if c == 'n' {
                o.no_sort = true;
            } else {
                print_usage(std::io::stdout());
                std::process::exit(0);
            }
        }
        's' | 'e' => {
            let val = match inline {
                Some(v) if !v.is_empty() => v,
                _ => {
                    *i += 1;
                    if *i >= args.len() {
                        usageerr_getopt(prog, &format!("Option {} requires an argument", c));
                    }
                    args[*i].clone()
                }
            };
            if c == 's' {
                o.src_override = Some(val);
            } else {
                o.extra_override_file = Some(val);
            }
        }
        _ => usageerr_getopt(prog, &format!("Unknown option: {}", c)),
    }
}

fn print_usage(mut w: impl Write) {
    let _ = writeln!(
        w,
        "Usage: dpkg-scansources [<option>...] <binary-path> [<override-file> [<path-prefix>]] > Sources"
    );
    let _ = writeln!(w);
    let _ = writeln!(w, "Options:");
    let _ = writeln!(
        w,
        "  -n, --no-sort            don't sort by package before outputting."
    );
    let _ = writeln!(w, "  -e, --extra-override <file>");
    let _ = writeln!(w, "                           use extra override file.");
    let _ = writeln!(w, "  -s, --source-override <file>");
    let _ = writeln!(
        w,
        "                           use file for additional source overrides, default"
    );
    let _ = writeln!(
        w,
        "                           is regular override file with .src appended."
    );
    let _ = writeln!(w, "      --debug              turn debugging on.");
    let _ = writeln!(w, "  -?, --help               show this help message.");
    let _ = writeln!(w, "      --version            show the version.");
    let _ = writeln!(w);
    let _ = writeln!(w, "See the man page for the full documentation.");
}

// ---------------------------------------------------------------------------
// main flow
// ---------------------------------------------------------------------------

pub fn execute(args: &[String]) -> i32 {
    let prog = prog_name(
        args.first()
            .map(|s| s.as_str())
            .unwrap_or("dpkg-scansources"),
    );
    let rest: &[String] = if args.len() > 1 { &args[1..] } else { &[] };
    let opts = getopt(rest, &prog);

    if !(1..=3).contains(&opts.operands.len()) {
        usageerr(&prog, "one to three arguments expected");
    }
    let mut ops = opts.operands.clone();
    while ops.len() < 2 {
        ops.push(String::new()); // push @ARGV, undef → treated as defined?
    }
    // perl: push undef if <2, push '' if <3 — undef vs '' differ for
    // `defined` checks! load_override $override if defined $override —
    // undef → skipped; '' → defined → load_override('') attempted.
    // Replicate: track definedness separately.
    let (dir, override_arg, prefix) = {
        let d = ops[0].clone();
        let o = if opts.operands.len() >= 2 {
            Some(opts.operands[1].clone())
        } else {
            None
        };
        let p = if opts.operands.len() >= 3 {
            opts.operands[2].clone()
        } else {
            String::new()
        };
        (d, o, p)
    };

    // load_override $override if defined $override
    let mut override_map = OverrideMap::new();
    if let Some(of) = &override_arg {
        match load_override(of, &prog) {
            Ok(m) => override_map = m,
            Err(d) => {
                warn_die(&prog, &d);
                return die_status();
            }
        }
    }
    // load_src_override $src_override, $override — needs raw override
    // filename for .src derivation
    match load_src_override(opts.src_override.as_deref(), override_arg.as_deref(), &prog) {
        Ok(m) => {
            for (k, v) in m {
                override_map.insert(k, v);
            }
        }
        Err(d) => {
            warn_die(&prog, &d);
            return die_status();
        }
    }
    // load_override_extra
    let mut extra_map: HashMap<String, HashMap<String, String>> = HashMap::new();
    if let Some(ef) = &opts.extra_override_file {
        match load_override_extra(ef, &prog) {
            Ok(m) => extra_map = m,
            Err(d) => {
                warn_die(&prog, &d);
                return die_status();
            }
        }
    }

    // find .dsc files
    let mut dsc_files = Vec::new();
    let mut st = FindState {
        seen: HashMap::new(),
    };
    find_dsc(&dir, &mut dsc_files, &mut st);

    // process each inside eval{}
    let mut sources: Vec<Stanza> = Vec::new();
    for f in &dsc_files {
        match process_dsc(&prefix, f, &override_map, &extra_map, &prog) {
            Ok(s) => sources.push(s),
            Err(d) => warn_die(&prog, &d),
        }
    }

    if !opts.no_sort {
        sort_sources(&mut sources);
    }

    let stdout = std::io::stdout();
    let mut w = stdout.lock();
    for s in &sources {
        let _ = write!(w, "{}", stanza_output(s));
        let _ = writeln!(w);
    }
    let _ = w.flush();
    0
}
