//! Sends one request and times it.

use std::error::Error;
use std::fmt;
use std::io;
use std::time::Duration;

use crate::target::Target;

/// What we learned from one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub status: u16,
    pub latency: Duration,
}

/// Every way a request can fail.
#[derive(Debug)]
pub enum ProbeError {
    /// The network failed: connection refused, host not found, and so on.
    Io(io::Error),
    /// We got an answer, but it wasn't HTTP. Holds the line we received.
    BadStatusLine(String),
}

/// Reads the status code out of the first line of an HTTP response.
///
/// `HTTP/1.1 200 OK` gives `Ok(200)`. A line that doesn't start with `HTTP/`,
/// or has no number after it, gives `Err(ProbeError::BadStatusLine(..))`.
pub fn parse_status_line(line: &str) -> Result<u16, ProbeError> {
    todo!("not written yet")
}

/// Sends one GET request to `target` and times it.
///
/// The clock starts just before connecting and stops once the whole response
/// has arrived.
pub fn probe(target: &Target) -> Result<Probe, ProbeError> {
    todo!("not written yet")
}

/// Lets `?` turn an `io::Error` into a `ProbeError` for you.
impl From<io::Error> for ProbeError {
    fn from(error: io::Error) -> Self {
        ProbeError::Io(error)
    }
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ProbeError::Io(error) => write!(f, "network error: {error}"),
            ProbeError::BadStatusLine(line) => write!(f, "not an HTTP response: '{line}'"),
        }
    }
}

impl Error for ProbeError {}
