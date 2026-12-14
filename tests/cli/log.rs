//! Every message has a timestamp.

use std::process::Output;

use super::{bare_cmd, clean_cmd};

/// Expects one line on stderr such as `2026-12-14T20:03:40.063985Z ERROR ...`,
/// and nothing on stdout.
fn assert_one_log_line(out: &Output, expected: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.stdout.is_empty());
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    let (time, rest) = stderr.split_once(' ').unwrap();
    assert!(time.parse::<jiff::Timestamp>().is_ok(), "{stderr}");
    assert!(rest.trim_start().starts_with("ERROR "), "{stderr}");
    assert!(stderr.contains(expected), "expected {expected}: {stderr}");
}

#[test]
fn errors_are_log_lines() {
    let args = ["restart", "--name=x", "--namespace=y"];
    // clap, the check of the variables, the settings, and a run.
    let out = bare_cmd().args(args).output().unwrap();
    assert_one_log_line(&out, "--lease");
    let out = clean_cmd().args(args).env("K8S_SCALE_X", "1").output();
    assert_one_log_line(&out.unwrap(), "unknown environment variable");
    let out = clean_cmd().args(args).env("K8S_SCALE_JOB", "").output();
    assert_one_log_line(&out.unwrap(), "--job");
    let run = |rust_log: &str| {
        clean_cmd()
            .args(args)
            .env("KUBECONFIG", "/nonexistent")
            .env("RUST_LOG", rust_log)
            .output()
            .unwrap()
    };
    assert_one_log_line(&run("info"), "failed to infer Kubernetes config");
    assert_one_log_line(&run("off"), "failed to infer Kubernetes config");
}
