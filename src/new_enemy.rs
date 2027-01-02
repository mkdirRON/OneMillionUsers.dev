//! The New Enemy: people join, leave and move files while everyone keeps
//! asking "can I see this?". A system fails if it answers as if a change that
//! it already confirmed never happened.

pub mod audit;
pub mod world;

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use reqwest::Client;
use tokio::task::JoinSet;

use crate::load::{self, Failure, Report};
use crate::probe::{Probe, client, probe};
use audit::{Answer, Entry, Mistakes, audit};
use world::{Request, World, pick};

/// How many changes we send at once while loading the starting data.
const AT_ONCE: usize = 20;

/// Loads the starting data into an empty system, sends it `rate` requests a
/// second for `seconds`, and then looks for wrong answers.
///
/// Stops with the reason if the starting data can't be loaded, or if our own
/// computer can't keep up.
pub async fn play(
    world: &World,
    servers: &[String],
    rate: NonZeroU32,
    seconds: NonZeroU32,
) -> Result<(Report, Option<Mistakes>), String> {
    if rate.get() > world.top_rate() {
        let top = world.top_rate();
        return Err(format!(
            "this company is too small for more than {top} requests a second"
        ));
    }
    let client = client().map_err(|error| error.to_string())?;
    let send = |server: usize, request: Request| {
        let (client, address) = (client.clone(), servers[server].clone());
        async move {
            let sent = Instant::now();
            let result = ask(&client, &address, request).await;
            let entry = Entry {
                request,
                server,
                sent,
                ended: Instant::now(),
                answer: result.as_ref().ok().map(|(answer, _)| *answer),
            };
            (entry, result.map(|(_, latency)| latency))
        }
    };

    // shortcut: keeps every request, about 4 MB a minute at 1,000 requests a
    // second. Audit one stage at a time once runs get long or fast.
    let mut log = Vec::new();
    let mut turns = (0..servers.len()).cycle();
    for batch in world.start.chunks(AT_ONCE) {
        let changes = batch.iter().map(|change| Request::Change(*change));
        let sending: JoinSet<_> = changes
            .zip(&mut turns)
            .map(|(change, server)| send(server, change))
            .collect();
        for (entry, result) in sending.join_all().await {
            if let Err(Failure::Theirs(reason) | Failure::Ours(reason)) = result {
                let (method, path) = entry.request.parts();
                let server = &servers[entry.server];
                return Err(format!("{method} {server}{path} failed: {reason}"));
            }
            log.push(entry);
        }
    }

    let (report, entries) = load::run(rate, seconds, |n| {
        // Any server will do, and only that way do we catch copies that disagree.
        let server = pick((n, "server"), servers.len() as u32) as usize;
        send(server, world.request(n, rate.get()))
    })
    .await
    .map_err(|problem| format!("This run doesn't count: {problem}"))?;
    log.extend(entries);
    Ok((report, audit(log)))
}

/// Sends a request to one server. Returns the answer and how long it took.
async fn ask(
    client: &Client,
    address: &str,
    request: Request,
) -> Result<(Answer, Duration), Failure> {
    let (method, path) = request.parts();
    let probe = probe(client, method, &format!("{address}{path}")).await?;
    Ok((read(request, &probe)?, probe.latency))
}

/// Reads the answer to a request. Anything that isn't in the API contract is a failure.
fn read(request: Request, probe: &Probe) -> Result<Answer, Failure> {
    let expected = match request {
        Request::Change(_) => 204,
        Request::Check { .. } => 200,
    };
    if probe.status != expected {
        let status = probe.status;
        return Err(Failure::Theirs(format!("status {status}, not {expected}")));
    }
    if let Request::Change(_) = request {
        return Ok(Answer::Done);
    }

    let mut body = probe.body.clone();
    body.retain(|byte| !byte.is_ascii_whitespace());
    match &body[..] {
        br#"{"allowed":true}"# => Ok(Answer::Allowed(true)),
        br#"{"allowed":false}"# => Ok(Answer::Allowed(false)),
        _ => Err(Failure::Theirs(
            r#"status 200, but not {"allowed": true} or {"allowed": false}"#.to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::world::{Change, Link, Thing};
    use super::*;

    #[test]
    fn only_the_answers_in_the_api_contract_count() {
        let (person, file) = (Thing::Person(1), Thing::File(1));
        let check = Request::Check { person, file };
        let change = Request::Change(Change::Add(Link {
            thing: person,
            holder: Thing::Group(1),
        }));
        let read = |request, status, body: &str| {
            let (latency, body) = (Duration::ZERO, body.into());
            read(
                request,
                &Probe {
                    status,
                    latency,
                    body,
                },
            )
            .ok()
        };

        assert_eq!(read(change, 204, ""), Some(Answer::Done));
        for (body, allowed) in [
            (r#"{"allowed": true}"#, true),
            ("{\"allowed\":true}", true),
            ("{\n  \"allowed\": false\n}\n", false),
        ] {
            assert_eq!(read(check, 200, body), Some(Answer::Allowed(allowed)));
        }

        for (request, status, body) in [
            (change, 200, ""),
            (change, 503, ""),
            (check, 204, ""),
            (check, 503, r#"{"allowed": true}"#),
            (check, 200, ""),
            (check, 200, "true"),
            (check, 200, r#"{"allowed": "true"}"#),
            (check, 200, r#"{"allowed": true, "allowed": false}"#),
        ] {
            assert_eq!(read(request, status, body), None, "{status} {body}");
        }
    }
}
