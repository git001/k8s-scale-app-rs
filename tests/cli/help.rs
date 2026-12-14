use super::bare_cmd;

#[test]
fn root_help_lists_scale_and_restart() {
    let out = bare_cmd().arg("--help").output().expect("run --help");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("scale"), "scale not in --help: {stdout}");
    assert!(
        stdout.contains("restart"),
        "restart not in --help: {stdout}"
    );
}

#[test]
fn scale_help_advertises_replicas_env() {
    let out = bare_cmd()
        .args(["scale", "--help"])
        .output()
        .expect("scale --help");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("K8S_SCALE_REPLICAS"));
    assert!(stdout.contains("K8S_SCALE_DEPLOYMENT"));
}

#[test]
fn restart_help_has_no_replicas_flag() {
    let out = bare_cmd()
        .args(["restart", "--help"])
        .output()
        .expect("restart --help");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("--replicas"),
        "restart should not accept --replicas"
    );
    assert!(stdout.contains("K8S_SCALE_DEPLOYMENT"));
}
