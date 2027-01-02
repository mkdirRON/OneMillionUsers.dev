//! Sends requests at a steady rate and adds up what happened.

use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::num::NonZeroU32;
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::time::interval;

use crate::probe::cause;

/// The latest we may send a request after it was due. Any later and the system
/// isn't getting the traffic we promised, so the run doesn't count.
pub const MAX_LAG: Duration = Duration::from_millis(50);

/// What happened in a run that counts.
#[derive(Debug, Default)]
pub struct Report {
    /// How long each successful request took, fastest first.
    // shortcut: keeps every time, about 1 MB a minute at 1,000 requests a second.
    // Long or very fast runs will need a summary instead.
    pub succeeded: Vec<Duration>,
    /// How many requests failed, by reason.
    pub failed: BTreeMap<String, usize>,
    /// The latest we sent a request after it was due.
    pub lag: Duration,
}

/// Why a request failed.
#[derive(Debug)]
pub enum Failure {
    /// The system gave no answer, or not one it's allowed to give.
    Theirs(String),
    /// Our own computer couldn't send it, so the run doesn't count.
    Ours(String),
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        let cause = cause(&error);
        if we_ran_out(&error) {
            Failure::Ours(format!("we couldn't open a connection: {cause}"))
        } else {
            Failure::Theirs(cause.to_string())
        }
    }
}

/// Sends `rate` requests a second for `seconds`, then waits for the last answers.
///
/// `send` gets the number of each request and sends it. It returns a line for
/// the log, and how long the request took.
///
/// Requests keep going out on schedule while earlier ones are still waiting,
/// because real users don't wait for each other.
///
/// Stops with the reason if our own computer can't keep up. The run then says
/// nothing about the system, so there is no report.
pub async fn run<T, F>(
    rate: NonZeroU32,
    seconds: NonZeroU32,
    mut send: impl FnMut(u64) -> F,
) -> Result<(Report, Vec<T>), String>
where
    T: Send + 'static,
    F: Future<Output = (T, Result<Duration, Failure>)> + Send + 'static,
{
    let total = u64::from(rate.get()) * u64::from(seconds.get());
    let mut sent = 0;
    let mut waiting = JoinSet::new();
    let mut report = Report::default();
    let mut log = Vec::new();

    // Requests give up after 1 second, so if nothing is answered, a second's
    // worth of them wait at once. Twice that leaves some to spare.
    make_room(rate.get().saturating_mul(2));

    // If we fall behind, this sends the missed requests at once to catch up.
    let mut schedule = interval(Duration::from_secs(1) / rate.get());
    loop {
        tokio::select! {
            due = schedule.tick(), if sent < total => {
                let request = send(sent);
                waiting.spawn(async move { (due.elapsed(), request.await) });
                sent += 1;
            }
            Some(finished) = waiting.join_next() => {
                let (lag, (entry, result)) = finished.expect("sending a request never panics");
                report.add(lag, result)?;
                log.push(entry);
            }
            else => break,
        }
    }

    report.succeeded.sort_unstable();
    Ok((report, log))
}

impl Report {
    /// Adds one finished request, or says why our own computer spoiled the run.
    fn add(&mut self, lag: Duration, result: Result<Duration, Failure>) -> Result<(), String> {
        if lag > MAX_LAG {
            return Err(format!(
                "we sent a request {lag:.0?} late, and the limit is {MAX_LAG:?}"
            ));
        }
        self.lag = self.lag.max(lag);

        let reason = match result {
            Ok(latency) => {
                self.succeeded.push(latency);
                return Ok(());
            }
            Err(Failure::Ours(problem)) => return Err(problem),
            Err(Failure::Theirs(reason)) => reason,
        };
        *self.failed.entry(reason).or_default() += 1;
        Ok(())
    }

    /// How many requests failed.
    pub fn failures(&self) -> usize {
        self.failed.values().sum()
    }

    /// The time within which `percent` of all requests succeeded, or `None` if
    /// fewer than that ever did.
    ///
    /// Failed requests count as slower than any other. Leaving them out would
    /// make a system look faster for refusing its slowest requests.
    pub fn within(&self, percent: usize) -> Option<Duration> {
        let requests = self.succeeded.len() + self.failures();
        let rank = (requests * percent).div_ceil(100);
        self.succeeded.get(rank.checked_sub(1)?).copied()
    }
}

/// Makes room for this many open connections before the clock starts.
///
/// Connections pile up when a system freezes, and that's when we can least
/// afford to be slowed down ourselves. If this fails, the run still stops by
/// itself when it runs out of room or falls behind.
fn make_room(connections: u32) {
    // A Mac allows a program only 256 open files, connections included, unless
    // it asks for more.
    let _ = rlimit::increase_nofile_limit(u64::MAX);

    // Linux pauses us for up to 30 ms every time it has to find more room. It
    // keeps the room once it has, so we fill it with files and close them again.
    let files: Vec<_> = (0..connections)
        .map_while(|_| File::open("/dev/null").ok())
        .collect();
    drop(files);
}

/// Whether our own computer ran out of something that every new connection
/// needs: open files, memory or local ports.
fn we_ran_out(error: &reqwest::Error) -> bool {
    let code = cause(error)
        .downcast_ref::<io::Error>()
        .and_then(io::Error::raw_os_error);
    matches!(
        code,
        Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM | libc::EADDRNOTAVAIL)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_requests_count_as_slower_than_any_other() {
        let mut report = Report {
            succeeded: (1..=99).map(Duration::from_millis).collect(),
            failed: BTreeMap::from([("status 503".to_string(), 1)]),
            lag: Duration::ZERO,
        };
        assert_eq!(report.within(50), Some(Duration::from_millis(50)));
        assert_eq!(report.within(99), Some(Duration::from_millis(99)));
        assert_eq!(report.within(100), None);

        // One more failure, and it's no longer true that 99% succeeded.
        report.failed.insert("operation timed out".to_string(), 1);
        assert_eq!(report.within(99), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_room_we_make_stays() {
        make_room(500);

        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let room = status.lines().find_map(|line| line.strip_prefix("FDSize:"));
        assert!(room.unwrap().trim().parse::<u32>().unwrap() >= 500);
    }
}
