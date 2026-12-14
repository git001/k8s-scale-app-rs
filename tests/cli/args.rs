//! The settings of the workload.

use super::clean_cmd;

#[test]
fn scale_rejects_negative_replicas_via_flag() {
    let out = clean_cmd()
        .args([
            "scale",
            "--deployment",
            "unused",
            "--namespace",
            "unused",
            "--replicas=-3",
            "--dry-run",
        ])
        .output()
        .expect("scale run");
    assert!(!out.status.success(), "expected non-zero exit");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(">= 0"),
        "expected validation msg, got: {stderr}"
    );
}

#[test]
fn scale_rejects_negative_replicas_via_env() {
    let out = clean_cmd()
        .args(["scale"])
        .env("K8S_SCALE_DEPLOYMENT", "unused")
        .env("K8S_SCALE_NAMESPACE", "unused")
        .env("K8S_SCALE_REPLICAS", "-3")
        .env("K8S_SCALE_DRY_RUN", "true")
        .output()
        .expect("scale run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(">= 0"),
        "expected validation msg, got: {stderr}"
    );
}

#[test]
fn scale_requires_deployment_arg() {
    let out = clean_cmd()
        .args(["scale", "--namespace", "unused", "--replicas", "1"])
        .output()
        .expect("scale run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--name") && stderr.contains("--deployment"),
        "expected missing-deployment error, got: {stderr}"
    );
}

#[test]
fn no_subcommand_fails() {
    let out = clean_cmd().output().expect("run without args");
    assert!(
        !out.status.success(),
        "invoking without subcommand should fail"
    );
}

#[test]
fn extra_ca_bundle_missing_file_fails_cleanly() {
    // No cluster contact happens: the CLI reads the CA file before it builds
    // the client. The kubeconfig only has to be valid, its server is not used.
    let out = clean_cmd()
        .args([
            "scale",
            "--deployment",
            "unused",
            "--namespace",
            "unused",
            "--replicas",
            "1",
            "--extra-ca-bundle",
            "/nonexistent/path/ca.pem",
            "--dry-run",
        ])
        .env(
            "KUBECONFIG",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/vtest/fixtures/kubeconfig.yaml"
            ),
        )
        .output()
        .expect("scale run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("failed to read CA bundle /nonexistent/path/ca.pem"),
        "unexpected error: {stderr}"
    );
}

#[test]
fn name_and_deployment_cannot_be_combined() {
    let out = clean_cmd()
        .args([
            "scale",
            "--name",
            "a",
            "--deployment",
            "b",
            "--namespace",
            "unused",
            "--replicas",
            "1",
        ])
        .output()
        .expect("scale run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cannot be used with"),
        "unexpected error: {stderr}"
    );
}

#[test]
fn unknown_kind_is_rejected() {
    let out = clean_cmd()
        .args([
            "restart",
            "--name",
            "a",
            "--namespace",
            "unused",
            "--kind",
            "daemonset",
        ])
        .output()
        .expect("restart run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("statefulset"),
        "expected the possible values, got: {stderr}"
    );
}
