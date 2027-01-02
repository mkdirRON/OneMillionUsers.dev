//! Sends one request and times it.

use std::error::Error;
use std::time::{Duration, Instant};

use reqwest::Client;
use reqwest::redirect::Policy;

/// How long a user waits for a complete answer before giving up.
pub const TIME_LIMIT: Duration = Duration::from_secs(1);

/// What we learned from one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub status: u16,
    pub latency: Duration,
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

/// Sends one GET request to `url` and times it, from just before connecting
/// until the whole response has arrived.
///
/// Running out of time and getting only part of a response are both errors.
pub async fn probe(client: &Client, url: &str) -> reqwest::Result<Probe> {
    let start = Instant::now();
    let mut response = client.get(url).send().await?;
    // Read the body piece by piece without keeping it, so a huge one can't fill our memory.
    while response.chunk().await?.is_some() {}
    Ok(Probe {
        status: response.status().as_u16(),
        latency: start.elapsed(),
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
