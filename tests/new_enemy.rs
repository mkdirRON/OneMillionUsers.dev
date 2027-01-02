//! Plays The New Enemy against servers that agree, and servers that don't.

use std::num::NonZeroU32;
use std::time::Duration;

use arena::load::Report;
use arena::new_enemy::audit::Mistakes;
use arena::new_enemy::play;
use arena::new_enemy::world::World;
use tokio::net::TcpListener;

#[path = "../examples/demo_server.rs"]
#[allow(dead_code)] // Nobody starts it by hand here.
mod demo_server;

#[tokio::test]
async fn servers_that_agree_never_give_a_wrong_answer() {
    let (report, mistakes) = play_demo(false).await;

    assert_eq!(report.failures(), 0, "{:?}", report.failed);
    assert!(mistakes.is_none(), "{mistakes:?}");
}

#[tokio::test]
async fn servers_that_hear_about_changes_late_leak_and_lock_out() {
    let (_, mistakes) = play_demo(true).await;

    let mistakes = mistakes.expect("somebody should notice");
    assert!(mistakes.leaks > 0 && mistakes.lockouts > 0, "{mistakes:?}");
    // They're 100 ms late, so the change they missed can't be much older.
    let missed = mistakes.missed.unwrap();
    let late = mistakes.first.sent - missed.ended;
    assert!(late < Duration::from_millis(200), "{late:?}");
}

#[tokio::test]
async fn refuses_to_send_more_than_the_company_can_take() {
    let rate = NonZeroU32::new(1_000_000).unwrap();

    let result = play(&World::new(2), &[], rate, NonZeroU32::MIN).await;

    assert!(result.unwrap_err().contains("too small"));
}

#[tokio::test]
async fn a_system_that_cannot_take_the_starting_data_is_an_error() {
    // Nobody is listening here.
    let server = "http://127.0.0.1:1".to_string();

    let result = play(&World::new(2), &[server], NonZeroU32::MIN, NonZeroU32::MIN).await;

    let problem = result.unwrap_err();
    assert!(
        problem.starts_with("PUT http://127.0.0.1:1/groups/"),
        "said: {problem}"
    );
    assert!(problem.contains("refused"), "said: {problem}");
}

/// Sends the demo servers 500 requests a second for 1 second. If this computer
/// was too busy for the run to count, it tries again.
async fn play_demo(late: bool) -> (Report, Option<Mistakes>) {
    let world = World::new(4);
    for _ in 0..5 {
        let mut listeners = Vec::new();
        for _ in 0..3 {
            listeners.push(TcpListener::bind("127.0.0.1:0").await.unwrap());
        }
        let servers: Vec<_> = listeners
            .iter()
            .map(|listener| format!("http://{}", listener.local_addr().unwrap()))
            .collect();
        let _running = demo_server::start(listeners, late);

        let rate = NonZeroU32::new(500).unwrap();
        match play(&world, &servers, rate, NonZeroU32::MIN).await {
            Ok(finished) => return finished,
            Err(problem) => eprintln!("trying again: {problem}"),
        }
    }
    panic!("this computer was too busy 5 times in a row");
}
