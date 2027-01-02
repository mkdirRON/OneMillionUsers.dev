//! Checks that traffic keeps arriving when a system is in trouble, and that we
//! throw the run out when we're the ones in trouble.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::num::NonZeroU32;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use arena::load::{MAX_LAG, Report, run};
use arena::probe::client;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

#[tokio::test]
async fn keeps_arriving_when_nobody_gets_an_answer() {
    // Connections are accepted by the operating system, but nobody replies.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let start = Instant::now();

    let report = send(&address(&listener), 100).await;

    assert_eq!(report.failures(), 100);
    // The last request is due after 990 ms, and then waits for a full second.
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(1990), "took only {took:?}");
}

#[tokio::test]
async fn only_a_2xx_answer_is_a_success() {
    let good = send(&serve(StatusCode::NO_CONTENT), 20).await;
    assert_eq!((good.succeeded.len(), good.failures()), (20, 0));

    let bad = send(&serve(StatusCode::SERVICE_UNAVAILABLE), 20).await;
    assert_eq!(bad.succeeded.len(), 0);
    assert_eq!(bad.failed["status 503"], 20);
}

#[tokio::test]
async fn a_run_where_we_fell_behind_does_not_count() {
    let url = serve(StatusCode::OK);
    // Hogs the only thread, as if our computer were too busy.
    let busy = async { thread::sleep(MAX_LAG * 3) };

    let client = client().unwrap();
    let (result, ()) = tokio::join!(run(&client, &url, per_second(100), ONE), busy);

    let problem = result.unwrap_err();
    assert!(problem.contains("late"), "said: {problem}");
}

/// Runs the real program, because a limit on open files covers a whole program.
#[test]
fn a_run_where_we_ran_out_of_connections_does_not_count() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = address(&listener);
    // Answers the first request and then goes quiet, so that connections pile up.
    // The thread hands both back at the end, which keeps them open until the test is over.
    let _server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        assert!(stream.read(&mut [0; 1024]).unwrap() > 0);
        stream
            .write_all(b"HTTP/1.1 204 No Content\r\n\r\n")
            .unwrap();
        (listener, stream)
    });

    let output = Command::new("sh")
        .args(["-c", "ulimit -n 50 && exec \"$0\" \"$@\""])
        .args([env!("CARGO_BIN_EXE_arena"), &url, "1000", "1"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("doesn't count"), "said: {said}");
    assert!(said.contains("Too many open files"), "said: {said}");
}

const ONE: NonZeroU32 = NonZeroU32::MIN;

fn per_second(rate: u32) -> NonZeroU32 {
    NonZeroU32::new(rate).unwrap()
}

/// Sends `rate` requests a second for 1 second. If this computer was too busy
/// for the run to count, it tries again, as the judge will.
async fn send(url: &str, rate: u32) -> Report {
    let client = client().unwrap();
    for _ in 0..5 {
        match run(&client, url, per_second(rate), ONE).await {
            Ok(report) => return report,
            Err(problem) => eprintln!("trying again: {problem}"),
        }
    }
    panic!("this computer was too busy 5 times in a row");
}

/// Starts a server that gives every request the same answer. Returns its URL.
fn serve(status: StatusCode) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = address(&listener);
    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
    let app = Router::new().route("/", get(status));
    tokio::spawn(async { axum::serve(listener, app).await });
    url
}

fn address(listener: &TcpListener) -> String {
    format!("http://{}", listener.local_addr().unwrap())
}
