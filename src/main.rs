// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! dpkg-scansources — generate a Sources index for a source dir.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use sigmaos_dpkg_scansources::{
    parse_override_file, render_sources, scan_sources_with_options, ScanOptions,
};

const USAGE: &str = "usage: dpkg-scansources [options] source-dir [override-file [path-prefix]]\n\
\x20  Scans source-dir for *.dsc files and prints a Sources index\n\
\x20  (deb822 stanzas sorted by Package/Version) to stdout.\n\
\x20options:\n\
\x20  -a, -A, --arch <arch>  filter .dsc entries by architecture\n\
\x20  -?, -h, --help         this help\n";

fn main() -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut override_file: Option<PathBuf> = None;
    let mut path_prefix: Option<String> = None;
    let mut opts = ScanOptions::default();

    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-h" | "--help" | "-?" => {
                eprint!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-a" | "-A" | "--arch" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dpkg-scansources: option {a} requires an argument");
                    return ExitCode::from(2);
                }
                opts.arch = Some(args[i].clone());
            }
            s if s.starts_with("--arch=") => {
                opts.arch = Some(s["--arch=".len()..].to_string());
            }
            s if s.starts_with('-') => {
                eprintln!("dpkg-scansources: unknown option {s:?}");
                return ExitCode::from(2);
            }
            s => {
                if dir.is_none() {
                    dir = Some(PathBuf::from(s));
                } else if override_file.is_none() {
                    override_file = Some(PathBuf::from(s));
                } else if path_prefix.is_none() {
                    path_prefix = Some(s.to_string());
                } else {
                    eprintln!("dpkg-scansources: unexpected argument {s:?}");
                    return ExitCode::from(2);
                }
            }
        }
        i += 1;
    }

    let Some(dir) = dir else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };

    if let Some(ov_path) = override_file {
        match fs::read_to_string(&ov_path) {
            Ok(text) => opts.overrides = parse_override_file(&text),
            Err(e) => {
                eprintln!("dpkg-scansources: read {}: {e}", ov_path.display());
                return ExitCode::from(1);
            }
        }
    }

    let dir_display = match path_prefix {
        Some(prefix) if !prefix.is_empty() => {
            format!("{}/{}", prefix.trim_end_matches('/'), dir.display())
        }
        _ => dir.to_string_lossy().to_string(),
    };
    match scan_sources_with_options(&dir, &opts).and_then(|e| render_sources(&e, &dir_display)) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("dpkg-scansources: {e}");
            ExitCode::from(1)
        }
    }
}
