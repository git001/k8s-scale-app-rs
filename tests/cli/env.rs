//! Unknown K8S_SCALE_* variables.

use super::clean_cmd;

/// A complete `scale` call whose only possible usage error is the environment.
fn scale_with_env(name: &str, value: &str) -> std::process::Output {
    clean_cmd()
        .args(["scale", "--name", "x", "--namespace", "y"])
        .env("K8S_SCALE_REPLICAS", "-1")
        .env(name, value)
        .output()
        .expect("scale run")
}

#[test]
fn unknown_env_var_is_a_usage_error() {
    let out = scale_with_env("K8S_SCALE_DRY_RUNN", "true");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("unknown environment variable: K8S_SCALE_DRY_RUNN"),
        "expected the name, got: {stderr}"
    );
    assert!(
        stderr.contains("K8S_SCALE_DRY_RUN,"),
        "expected the known names, got: {stderr}"
    );
}

#[test]
fn unknown_env_var_is_named_before_a_missing_argument() {
    let out = clean_cmd()
        .args(["scale", "--name", "x", "--namespace", "y"])
        .env("K8S_SCALE_REPLICA", "2")
        .output()
        .expect("scale run");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("unknown environment variable: K8S_SCALE_REPLICA"),
        "expected the typo as the cause, got: {stderr}"
    );
}

#[test]
fn help_works_despite_an_unknown_env_var() {
    let out = clean_cmd()
        .arg("--help")
        .env("K8S_SCALE_BOGUS", "1")
        .output()
        .expect("run --help");
    assert!(out.status.success());
}

#[test]
fn service_links_are_not_unknown_env_vars() {
    // What Kubernetes sets for a Service named k8s-scale-app-rs. The run gets
    // past the check and fails on the negative replica count instead.
    for name in [
        "K8S_SCALE_APP_RS_SERVICE_HOST",
        "K8S_SCALE_APP_RS_SERVICE_PORT",
        "K8S_SCALE_APP_RS_SERVICE_PORT_HTTPS",
        "K8S_SCALE_APP_RS_PORT",
        "K8S_SCALE_APP_RS_PORT_8443_TCP",
        "K8S_SCALE_APP_RS_PORT_8443_TCP_ADDR",
    ] {
        let out = scale_with_env(name, "1");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("--replicas must be >= 0"),
            "{name} should pass the check, got: {stderr}"
        );
    }
}

#[test]
fn other_prefixes_are_not_checked() {
    let out = scale_with_env("K8S_SCALEX", "1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--replicas must be >= 0"),
        "K8S_SCALEX should pass the check, got: {stderr}"
    );
}
