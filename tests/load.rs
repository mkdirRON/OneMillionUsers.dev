//! Checks that traffic keeps arriving when a system is in trouble, and that we
//! throw the run out when we're the ones in trouble.

use std::future::pending;
use std::net::TcpListener;
use std::num::NonZeroU32;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use arena::load::{Failure, MAX_LAG, Report, run};
use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use tokio::time::sleep;

#[tokio::test]
async fn keeps_arriving_when_nobody_gets_an_answer() {
    let start = Instant::now();

    let (report, _) = send(100, |n| async move {
        sleep(Duration::from_secs(1)).await;
        (n, Err(Failure::Theirs("no answer".to_string())))
    })
    .await;

    assert_eq!(report.failed["no answer"], 100);
    // The last request is due after 990 ms, and then waits for a full second.
    let took = start.elapsed();
    assert!(took >= Duration::from_millis(1990), "took only {took:?}");
}

#[tokio::test]
async fn adds_up_the_results_and_keeps_the_log() {
    let (report, mut log) = send(20, |n| async move {
        let result = match n {
            0..5 => Err(Failure::Theirs("status 503".to_string())),
            _ => Ok(Duration::from_millis(n)),
        };
        (n, result)
    })
    .await;

    assert_eq!(report.failed["status 503"], 5);
    assert_eq!(report.succeeded.len(), 15);
    log.sort_unstable();
    assert_eq!(log, Vec::from_iter(0..20));
}

#[tokio::test]
async fn a_run_where_we_fell_behind_does_not_count() {
    let traffic = run(per_second(100), ONE, |_| async { ((), Ok(Duration::ZERO)) });
    // Hogs the only thread, as if our computer were too busy.
    let busy = async { thread::sleep(MAX_LAG * 3) };

    let (result, ()) = tokio::join!(traffic, busy);

    let problem = result.unwrap_err();
    assert!(problem.contains("late"), "said: {problem}");
}

/// Runs the real program, because a limit on open files covers a whole program.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_where_we_ran_out_of_connections_does_not_count() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
    // Confirms every change but never answers a check, so that connections pile up.
    let app = Router::new()
        .route("/check", get(pending::<()>))
        .fallback(async || StatusCode::NO_CONTENT);
    tokio::spawn(async { axum::serve(listener, app).await });

    let output = Command::new("sh")
        .args(["-c", "ulimit -n 50 && exec \"$0\" \"$@\""])
        .args([env!("CARGO_BIN_EXE_arena"), "1000", "1", &url])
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
async fn send<F>(rate: u32, request: fn(u64) -> F) -> (Report, Vec<u64>)
where
    F: Future<Output = (u64, Result<Duration, Failure>)> + Send + 'static,
{
    for _ in 0..5 {
        match run(per_second(rate), ONE, request).await {
            Ok(finished) => return finished,
            Err(problem) => eprintln!("trying again: {problem}"),
        }
    }
    panic!("this computer was too busy 5 times in a row");
}
