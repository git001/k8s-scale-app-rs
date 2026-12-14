//! Why a run ends without success, and how a failed API call is judged.

use std::future::Future;
use std::time::Duration;

/// Missing or invalid settings. clap uses the same code.
pub const EXIT_CONFIG: u8 = 2;
/// The API server answered with an error, or the action failed.
pub const EXIT_API: u8 = 70;
/// Another run holds the claim, or a rollout is in progress.
pub const EXIT_BUSY: u8 = 75;
/// The Lease is missing, or the access to it is not permitted.
pub const EXIT_LEASE: u8 = 77;

/// Limit of one API call.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct Failure {
    pub code: u8,
    pub error: anyhow::Error,
}

impl Failure {
    pub fn new(code: u8, error: impl Into<anyhow::Error>) -> Self {
        Failure {
            code,
            error: error.into(),
        }
    }

    /// The error and its causes. Many errors repeat the text of their cause.
    pub fn message(&self) -> String {
        let mut message = String::new();
        for cause in self.error.chain().map(ToString::to_string) {
            if message.is_empty() {
                message = cause;
            } else if !message.contains(&cause) {
                message = format!("{message}: {cause}");
            }
        }
        message
    }

    pub fn api(error: CallError, context: String) -> Self {
        Failure::new(EXIT_API, anyhow::Error::new(error).context(context))
    }
}

/// Everything before the first request, e.g. no kubeconfig.
impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Failure { code: 1, error }
    }
}

#[derive(Debug)]
pub enum CallError {
    Kube(Box<kube::Error>),
    Timeout,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::Kube(error) => match error.as_ref() {
                kube::Error::Api(status) => write!(f, "{} ({})", status.message, status.code),
                error => error.fmt(f),
            },
            CallError::Timeout => write!(f, "no answer within {} seconds", CALL_TIMEOUT.as_secs()),
        }
    }
}

impl std::error::Error for CallError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CallError::Kube(error) if self.status().is_none() => error.source(),
            _ => None,
        }
    }
}

impl CallError {
    /// The HTTP status, if the API server answered with an error.
    pub fn status(&self) -> Option<u16> {
        match self {
            CallError::Kube(error) => match error.as_ref() {
                kube::Error::Api(status) => Some(status.code),
                _ => None,
            },
            CallError::Timeout => None,
        }
    }

    /// Whether the API server may have applied the request. Only a 4xx and a
    /// refused connection rule that out.
    pub fn maybe_applied(&self) -> bool {
        match self.status() {
            Some(code) => !(400..500).contains(&code),
            None => !self.connection_refused(),
        }
    }

    fn connection_refused(&self) -> bool {
        let mut cause: Option<&(dyn std::error::Error + 'static)> = match self {
            CallError::Kube(error) => Some(error.as_ref()),
            CallError::Timeout => None,
        };
        while let Some(error) = cause {
            if let Some(io) = error.downcast_ref::<std::io::Error>()
                && io.kind() == std::io::ErrorKind::ConnectionRefused
            {
                return true;
            }
            cause = error.source();
        }
        false
    }
}

/// Runs one API call with a time limit.
pub async fn call<T>(request: impl Future<Output = kube::Result<T>>) -> Result<T, CallError> {
    match tokio::time::timeout(CALL_TIMEOUT, request).await {
        Ok(result) => result.map_err(|error| CallError::Kube(Box::new(error))),
        Err(_) => Err(CallError::Timeout),
    }
}
