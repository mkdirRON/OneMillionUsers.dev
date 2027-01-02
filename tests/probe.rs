//! Points the probe at small fake servers that behave well or badly.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use arena::probe::{Probe, TIME_LIMIT, client, probe};
use reqwest::Method;

const STEP: Duration = Duration::from_millis(100);

#[tokio::test]
async fn returns_the_status() {
    let url = serve(&["HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"]);

    assert_eq!(send(&url).await.unwrap().status, 404);
}

#[tokio::test]
async fn does_not_follow_redirects() {
    let url = serve(&[
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n",
    ]);

    assert_eq!(send(&url).await.unwrap().status, 302);
}

#[tokio::test]
async fn times_the_whole_response() {
    let url = serve(&["HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n", "the body"]);

    let latency = send(&url).await.unwrap().latency;
    assert!(latency >= STEP * 2, "measured only {latency:?}");
}

#[tokio::test]
async fn keeps_only_the_first_100_bytes_of_the_body() {
    let sixty = "123456789 123456789 123456789 123456789 123456789 123456789 ";
    let url = serve(&[
        "HTTP/1.1 200 OK\r\nContent-Length: 180\r\n\r\n",
        sixty,
        sixty,
        sixty,
    ]);

    let body = send(&url).await.unwrap().body;
    assert_eq!(body, sixty.repeat(2).as_bytes()[..100]);
}

#[tokio::test]
async fn a_reply_cut_off_halfway_is_an_error() {
    let url = serve(&["HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nonly a few bytes"]);

    assert!(send(&url).await.is_err());
}

#[tokio::test]
async fn a_reply_that_is_not_http_is_an_error() {
    for reply in ["SMTP 220 ready\r\n", ""] {
        assert!(send(&serve(&[reply])).await.is_err(), "for {reply:?}");
    }
}

#[tokio::test]
async fn gives_up_on_a_server_that_never_answers() {
    // Connections are accepted by the operating system, but nobody replies.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());

    gives_up_on_time(&url).await;
}

#[tokio::test]
async fn gives_up_on_a_reply_that_never_ends() {
    // A piece arrives every 100 ms, so only a limit on the whole response helps.
    let mut pieces = vec!["HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n"];
    pieces.extend(["."; 50]);

    gives_up_on_time(&serve(&pieces)).await;
}

#[tokio::test]
async fn a_refused_connection_is_an_error() {
    // Take a free port, then let go of it so that nothing is listening.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);

    assert!(send(&url).await.unwrap_err().is_connect());
}

async fn send(url: &str) -> reqwest::Result<Probe> {
    probe(&client().unwrap(), Method::GET, url).await
}

async fn gives_up_on_time(url: &str) {
    let start = Instant::now();
    let error = send(url).await.unwrap_err();
    let waited = start.elapsed();

    assert!(error.is_timeout(), "got {error:?}");
    assert!(
        waited >= TIME_LIMIT && waited < TIME_LIMIT * 2,
        "waited {waited:?}"
    );
}

/// Starts a server that answers one request with `pieces`, waiting 100 ms
/// before each, then hangs up. Returns its URL.
fn serve(pieces: &[&'static str]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let pieces = pieces.to_vec();

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut chunk = [0; 1024];
        while !request.ends_with(b"\r\n\r\n") {
            let count = stream.read(&mut chunk).unwrap();
            assert!(count > 0, "the client hung up mid-request");
            request.extend_from_slice(&chunk[..count]);
        }
        for piece in pieces {
            thread::sleep(STEP);
            // The client may have given up already, which some tests want.
            if stream.write_all(piece.as_bytes()).is_err() {
                return;
            }
        }
    });

    url
}
