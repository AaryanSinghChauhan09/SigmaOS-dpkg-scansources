// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use std::fs;
use std::process::Command;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_dpkg-scansources")
}

#[test]
fn help_prints_usage_and_exits_zero_aaa() {
    // Arrange
    let mut cmd = Command::new(bin_path());
    cmd.arg("--help");

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage: dpkg-scansources"));
}

#[test]
fn unknown_option_exits_two_aaa() {
    // Arrange
    let mut cmd = Command::new(bin_path());
    cmd.arg("--invalid-flag");

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown option"));
}

#[test]
fn missing_directory_exits_one_aaa() {
    // Arrange
    let missing = std::env::temp_dir().join(format!("scansrc-missing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&missing);
    let mut cmd = Command::new(bin_path());
    cmd.arg(missing);

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn arch_filter_and_override_injection_work_aaa() {
    // Arrange
    let d = tempfile::tempdir().unwrap();
    let tar = b"fake-tarball";
    fs::write(d.path().join("foo_1.0.tar.gz"), tar).unwrap();
    fs::write(
        d.path().join("foo_1.0.dsc"),
        "Format: 3.0 (native)\nSource: foo\nArchitecture: amd64\nVersion: 1.0\nMaintainer: Old <old@ex>\nFiles:\n 0000 12 foo_1.0.tar.gz\n",
    )
    .unwrap();
    fs::write(d.path().join("bar_1.0.tar.gz"), tar).unwrap();
    fs::write(
        d.path().join("bar_1.0.dsc"),
        "Format: 3.0 (native)\nSource: bar\nArchitecture: arm64\nVersion: 1.0\nFiles:\n 0000 12 bar_1.0.tar.gz\n",
    )
    .unwrap();
    let ov = d.path().join("override");
    fs::write(&ov, "foo optional devel New Maint <new@ex>\n").unwrap();

    let mut cmd = Command::new(bin_path());
    cmd.args([
        "-A",
        "amd64",
        d.path().to_str().unwrap(),
        ov.to_str().unwrap(),
    ]);

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Package: foo\n"));
    assert!(!stdout.contains("Package: bar\n"));
    assert!(stdout.contains("Priority: optional\n"));
    assert!(stdout.contains("Section: devel\n"));
    assert!(stdout.contains("Maintainer: New Maint <new@ex>\n"));
}
