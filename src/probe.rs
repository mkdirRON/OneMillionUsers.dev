//! Sends one request and times it.

use std::error::Error;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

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
    let bad_line = || ProbeError::BadStatusLine(line.to_string());

    let mut words = line.split_whitespace();
    let version = words.next().ok_or_else(bad_line)?;
    let code = words.next().ok_or_else(bad_line)?;

    if !version.starts_with("HTTP/") {
        return Err(bad_line());
    }
    code.parse().map_err(|_| bad_line())
}

/// Sends one GET request to `target` and times it.
///
/// The clock starts just before connecting and stops once the whole response
/// has arrived.
pub fn probe(target: &Target) -> Result<Probe, ProbeError> {
    // shortcut: no time limit, so a silent server hangs us. Add one before load testing.
    let start = Instant::now();
    let mut stream = TcpStream::connect((target.host.as_str(), target.port))?;
    // Closing the connection is how we know the response is complete.
    write!(
        stream,
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n\r\n",
        target.path, target.host, target.port
    )?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    let latency = start.elapsed();

    let text = String::from_utf8_lossy(&response);
    let status = parse_status_line(text.lines().next().unwrap_or(""))?;
    Ok(Probe { status, latency })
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
