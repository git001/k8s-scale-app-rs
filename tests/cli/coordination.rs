//! The settings of the run coordination. Each error comes before any request.

use std::process::Output;

use super::{bare_cmd, usage_error};

/// A complete call except for the variables of the run coordination.
fn restart_with(env: &[(&str, &str)]) -> Output {
    bare_cmd()
        .args(["restart", "--name", "x", "--namespace", "y"])
        .env("KUBECONFIG", "/nonexistent")
        .envs(env.iter().copied())
        .output()
        .expect("restart run")
}

#[test]
fn a_missing_setting_is_a_usage_error() {
    const LEASE: (&str, &str) = ("K8S_SCALE_LEASE", "lock");
    const JOB: (&str, &str) = ("K8S_SCALE_JOB", "job");
    const API: (&str, &str) = ("K8S_SCALE_TRIGGER", "api");
    for (env, missing) in [
        (&[JOB, API][..], "--lease"),
        (&[LEASE, API], "--job"),
        (&[LEASE, JOB], "--run-key"),
        (&[LEASE, JOB], "--trigger"),
        (
            &[LEASE, JOB, ("K8S_SCALE_TRIGGER", "schedule")],
            "--schedule",
        ),
    ] {
        let stderr = usage_error(&restart_with(env));
        assert!(stderr.contains(missing), "expected {missing}: {stderr}");
    }
}

#[test]
fn an_invalid_setting_is_a_usage_error() {
    for (name, value, expected) in [
        ("K8S_SCALE_JOB", "", "--job"),
        ("K8S_SCALE_RUN_KEY", "", "--run-key"),
        ("K8S_SCALE_TRIGGER", "cron", "schedule, api"),
        ("K8S_SCALE_SCHEDULE", "@every 5m", "invalid schedule"),
        ("K8S_SCALE_SCHEDULE_TZ", "Mars/Olympus", "unknown time zone"),
        (
            "K8S_SCALE_DEDUPE_HTTP_WINDOW_SECONDS",
            "4",
            "--dedupe-http-window-seconds",
        ),
        (
            "K8S_SCALE_DEDUPE_HISTORY_SIZE",
            "0",
            "--dedupe-history-size",
        ),
        (
            "K8S_SCALE_DEDUPE_CLAIM_TTL_SECONDS",
            "119",
            "--dedupe-claim-ttl-seconds",
        ),
        (
            "K8S_SCALE_DEDUPE_CLAIM_TTL",
            "300",
            "unknown environment variable",
        ),
    ] {
        let mut env = vec![
            ("K8S_SCALE_LEASE", "lock"),
            ("K8S_SCALE_JOB", "job"),
            ("K8S_SCALE_TRIGGER", "schedule"),
            ("K8S_SCALE_SCHEDULE", "0 0 * * *"),
        ];
        env.push((name, value));
        let stderr = usage_error(&restart_with(&env));
        assert!(stderr.contains(expected), "{name}={value}: {stderr}");
    }
}

#[test]
fn complete_settings_get_past_the_checks() {
    // The kubeconfig does not exist, so the run ends there.
    let out = restart_with(&[
        ("K8S_SCALE_LEASE", "lock"),
        ("K8S_SCALE_JOB", "job"),
        ("K8S_SCALE_TRIGGER", "schedule"),
        ("K8S_SCALE_SCHEDULE", "0 6,7 * * 1-5"),
        ("K8S_SCALE_SCHEDULE_TZ", "UTC"),
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("failed to infer Kubernetes config"),
        "{stderr}"
    );
}
