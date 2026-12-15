// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use std::fs;
use std::process::Command;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_dpkg-scansources")
}

fn dsc(dir: &std::path::Path, name: &str, source: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join(name),
        format!(
            "Format: 3.0 (native)\nSource: {}\nVersion: 1.0-1\nBinary: {}\nArchitecture: all\nMaintainer: M <m@x>\nFiles:\n 0123456789abcdef0123456789abcdef 10 f.tar.gz\n",
            source, source
        ),
    )
    .unwrap();
}

#[test]
fn help_prints_usage_to_stdout_and_exits_zero_aaa() {
    // Arrange
    let mut cmd = Command::new(bin_path());
    cmd.arg("--help");

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Usage: dpkg-scansources"));
    assert!(stdout.contains("--no-sort"));
    assert!(out.stderr.is_empty());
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
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Unknown option: invalid-flag"));
    assert!(stderr.contains("Use --help for program usage information."));
}

#[test]
fn missing_directory_scans_nothing_and_exits_zero_aaa() {
    // Arrange — a nonexistent top is a non-directory wanted() candidate;
    // it does not end in .dsc so nothing is emitted (real rc=0).
    let mut cmd = Command::new(bin_path());
    cmd.arg("/nonexistent-dir-xyz");

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn missing_dsc_file_reports_cannot_read_and_exits_zero_aaa() {
    // Arrange — a .dsc top in an existing directory that does not exist
    // is still wanted()'d; process_dsc dies inside eval{} -> warn,
    // continue, rc=0.
    let mut cmd = Command::new(bin_path());
    cmd.arg("/tmp/definitely-missing-xyz.dsc");

    // Act
    let out = cmd.output().expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot read /tmp/definitely-missing-xyz.dsc"));
    assert!(out.stdout.is_empty());
}

#[test]
fn scans_dsc_recursively_and_renames_source_to_package_aaa() {
    // Arrange
    let tmp = std::env::temp_dir().join(format!("ss-scan-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    dsc(&tmp.join("pkg1"), "a_1.0-1.dsc", "aaa");
    dsc(&tmp.join("pkg2/sub"), "b_2.0-1.dsc", "bbb");

    // Act
    let out = Command::new(bin_path())
        .arg(&tmp)
        .output()
        .expect("spawn dpkg-scansources");

    // Assert — sorted by Package.Version: aaa before bbb
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let pa = stdout.find("Package: aaa").expect("aaa stanza");
    let pb = stdout.find("Package: bbb").expect("bbb stanza");
    assert!(pa < pb);
    assert!(stdout.contains("Directory:"));
    assert!(stdout.contains("Checksums-Sha256:"));
    assert!(stdout.contains("Files:"));
    assert!(!stdout.contains("Source:"));

    // Act — -n preserves traversal order
    let out_n = Command::new(bin_path())
        .arg("-n")
        .arg(&tmp)
        .output()
        .expect("spawn dpkg-scansources -n");
    let stdout_n = String::from_utf8_lossy(&out_n.stdout);
    assert!(stdout_n.contains("Package: aaa"));
    assert!(stdout_n.contains("Package: bbb"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn override_file_sets_priority_section_and_directory_prefix_aaa() {
    // Arrange
    let tmp = std::env::temp_dir().join(format!("ss-scan-ovr-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    dsc(&tmp.join("pkg1"), "a_1.0-1.dsc", "aaa");
    let ovr = tmp.join("override");
    fs::write(&ovr, "aaa required misc-section Maint Name <m@n>\n").unwrap();

    // Act
    let out = Command::new(bin_path())
        .arg(tmp.join("pkg1"))
        .arg(&ovr)
        .arg("pool/main/")
        .output()
        .expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Priority: required"));
    assert!(stdout.contains("Section: misc-section"));
    assert!(stdout.contains("Maintainer: Maint Name <m@n>"));
    // Directory = prefix . dirname(file) verbatim (absolute arg ->
    // absolute dir component, prefix concatenated directly).
    let expected = format!("Directory: pool/main/{}", tmp.join("pkg1").display());
    assert!(stdout.contains(&expected));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn invalid_override_entry_warns_and_continues_aaa() {
    // Arrange
    let tmp = std::env::temp_dir().join(format!("ss-scan-badovr-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    dsc(&tmp.join("pkg1"), "a_1.0-1.dsc", "aaa");
    let ovr = tmp.join("override");
    fs::write(&ovr, "onlytwo fields\naaa optional s\n").unwrap();

    // Act
    let out = Command::new(bin_path())
        .arg(tmp.join("pkg1"))
        .arg(&ovr)
        .output()
        .expect("spawn dpkg-scansources");

    // Assert
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("invalid override entry at line 1 (2 fields)"));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Package: aaa"));

    let _ = fs::remove_dir_all(&tmp);
}
