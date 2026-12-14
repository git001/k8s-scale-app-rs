use super::*;

/// The source of the occurrence with all settings for it, or without some.
fn source_of(args: &[&str]) -> &'static str {
    let base = [
        "k8s-scale-app-rs",
        "restart",
        "--name=web",
        "--namespace=demo",
        "--lease=lock",
        "--job=job",
        "--schedule=0 0 * * *",
    ];
    let cli = Cli::try_parse_from(base.iter().chain(args)).unwrap();
    match cli.command {
        Command::Restart(args) => args.common.coordination.source().as_str(),
        Command::Scale(_) => unreachable!(),
    }
}

#[test]
fn a_given_run_key_comes_before_the_trigger() {
    assert_eq!(source_of(&["--run-key=x", "--trigger=schedule"]), "run-key");
    assert_eq!(source_of(&["--run-key=x", "--trigger=api"]), "run-key");
    assert_eq!(source_of(&["--trigger=schedule"]), "schedule");
    // A schedule alone does not make the run a scheduled one.
    assert_eq!(source_of(&["--trigger=api"]), "api");
}
