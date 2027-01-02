//! Sends one request and times it.

use std::error::Error;
use std::time::{Duration, Instant};

use reqwest::redirect::Policy;
use reqwest::{Client, Method};

/// How long a user waits for a complete answer before giving up.
pub const TIME_LIMIT: Duration = Duration::from_secs(1);

/// How much of an answer we keep, in bytes. The longest one we expect is far shorter.
const BODY_LIMIT: usize = 100;

/// What we learned from one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub status: u16,
    pub latency: Duration,
    /// The first 100 bytes of the answer.
    pub body: Vec<u8>,
}

/// Makes the client that sends our requests.
///
/// It ignores proxy settings and doesn't follow redirects, so we only ever
/// measure the server we were pointed at.
pub fn client() -> reqwest::Result<Client> {
    Client::builder()
        .timeout(TIME_LIMIT)
        .redirect(Policy::none())
        .no_proxy()
        .build()
}

/// Sends one request to `url` and times it, from just before connecting
/// until the whole response has arrived.
///
/// Running out of time and getting only part of a response are both errors.
pub async fn probe(client: &Client, method: Method, url: &str) -> reqwest::Result<Probe> {
    let start = Instant::now();
    let mut response = client.request(method, url).send().await?;
    // Read the body piece by piece and keep only the start, so a huge one can't fill our memory.
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await? {
        let room = BODY_LIMIT - body.len();
        body.extend_from_slice(&piece[..piece.len().min(room)]);
    }
    Ok(Probe {
        status: response.status().as_u16(),
        latency: start.elapsed(),
        body,
    })
}

/// The cause underneath an error. The error itself only says that the request failed.
pub fn cause(error: &reqwest::Error) -> &(dyn Error + 'static) {
    let mut cause: &(dyn Error + 'static) = error;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    cause
}
