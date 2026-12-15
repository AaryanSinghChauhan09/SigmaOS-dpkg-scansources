// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! dpkg-scansources — generate a Sources index for a source dir.

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    ExitCode::from(sigmaos_dpkg_scansources::execute(&args) as u8)
}
