// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! dpkg-scansources — generate a Sources index for a source dir.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use sigmaos_dpkg_scansources::{render_sources, scan_sources};

const USAGE: &str = "usage: dpkg-scansources [options] source-dir\n\
\x20  Scans source-dir for *.dsc files and prints a Sources index\n\
\x20  (deb822 stanzas sorted by Package/Version) to stdout.\n\
\x20options:\n\
\x20  -h, --help     this help\n";

fn main() -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    for a in env::args().skip(1) {
        match a.as_str() {
            "-h" | "--help" => {
                eprint!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') => {
                eprintln!("dpkg-scansources: unknown option {s:?}");
                return ExitCode::from(2);
            }
            s => dir = Some(PathBuf::from(s)),
        }
    }
    let Some(dir) = dir else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let dir_display = dir.to_string_lossy().to_string();
    match scan_sources(&dir).and_then(|e| render_sources(&e, &dir_display)) {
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
