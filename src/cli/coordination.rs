use clap::builder::NonEmptyStringValueParser;
use clap::{ArgGroup, Args, ValueEnum};

use crate::lease::Settings;
use crate::run_key::Source;

/// What starts the run.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Trigger {
    Schedule,
    Api,
}

/// Which run this is, and the Lease that lets each run act once.
#[derive(Args, Debug)]
#[command(next_help_heading = "Run coordination")]
#[command(group(
    ArgGroup::new("run")
        .required(true)
        .multiple(true)
        .args(["run_key", "trigger"])
))]
pub struct CoordinationArgs {
    /// Name of the Lease of this job, in the namespace of the workload
    #[arg(long, env = "K8S_SCALE_LEASE", value_parser = NonEmptyStringValueParser::new())]
    pub lease: String,

    /// Name of the job, the first part of the run key
    #[arg(long, env = "K8S_SCALE_JOB", value_parser = NonEmptyStringValueParser::new())]
    pub job: String,

    /// What starts the run: each occurrence of the schedule, or each time
    /// window of the API, acts once
    #[arg(long, env = "K8S_SCALE_TRIGGER", value_enum)]
    pub trigger: Option<Trigger>,

    /// Cron pattern of the job, for --trigger schedule
    #[arg(
        long,
        env = "K8S_SCALE_SCHEDULE",
        required_if_eq("trigger", "schedule")
    )]
    pub schedule: Option<String>,

    /// Time zone of the schedule
    #[arg(long, env = "K8S_SCALE_SCHEDULE_TZ", default_value = "UTC")]
    pub schedule_tz: String,

    /// The second part of the run key, instead of the one from the trigger
    #[arg(long, env = "K8S_SCALE_RUN_KEY", value_parser = NonEmptyStringValueParser::new())]
    pub run_key: Option<String>,

    /// Act even if this run already happened or another one is active
    #[arg(long, env = "K8S_SCALE_FORCE", default_value_t = false)]
    pub force: bool,

    /// Name of the pod, part of the holder identity in the Lease
    #[arg(long, env = "POD_NAME", default_value = "unknown")]
    pub pod_name: String,

    /// Prefix of the annotations at the Lease and at the workload
    #[arg(long, env = "K8S_SCALE_DEDUPE_ANNOTATION_PREFIX",
          default_value = "k8s-scale-app-rs.git001.github.io",
          value_parser = NonEmptyStringValueParser::new())]
    pub dedupe_annotation_prefix: String,

    /// After this time, at least 120 seconds, the claim of a run that did not
    /// end can be taken over
    #[arg(long, env = "K8S_SCALE_DEDUPE_CLAIM_TTL_SECONDS", default_value_t = 300,
          value_parser = clap::value_parser!(i32).range(120..))]
    pub dedupe_claim_ttl_seconds: i32,

    /// Number of finished runs that the Lease remembers
    #[arg(long, env = "K8S_SCALE_DEDUPE_HISTORY_SIZE", default_value_t = 32,
          value_parser = clap::value_parser!(u16).range(1..))]
    pub dedupe_history_size: u16,

    /// Length of the time window for --trigger api
    #[arg(long, env = "K8S_SCALE_DEDUPE_HTTP_WINDOW_SECONDS", default_value_t = 30,
          value_parser = clap::value_parser!(i64).range(5..))]
    pub dedupe_http_window_seconds: i64,
}

impl CoordinationArgs {
    pub fn source(&self) -> Source<'_> {
        match (&self.run_key, self.trigger) {
            (Some(value), _) => Source::Explicit(value),
            (None, Some(Trigger::Schedule)) => Source::Schedule {
                pattern: self
                    .schedule
                    .as_deref()
                    .expect("clap requires --schedule with --trigger schedule"),
                time_zone: &self.schedule_tz,
            },
            (None, Some(Trigger::Api)) => Source::Api {
                window_seconds: self.dedupe_http_window_seconds,
            },
            (None, None) => unreachable!("clap requires --run-key or --trigger"),
        }
    }

    pub fn settings(&self) -> Settings {
        Settings {
            name: self.lease.clone(),
            annotation_prefix: self.dedupe_annotation_prefix.clone(),
            claim_ttl_seconds: self.dedupe_claim_ttl_seconds,
            history_size: self.dedupe_history_size.into(),
            force: self.force,
        }
    }
}
