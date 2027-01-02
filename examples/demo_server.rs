//! A small API to practise on. Start it with `cargo run --example demo_server`.

use std::io;
use std::thread;
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use tokio::net::TcpListener;
use tokio::time::sleep;

// One thread does all the work, so blocking it freezes the whole server.
#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let app = Router::new()
        .route("/", get("hello\n"))
        .route("/slow", get(slow))
        .route(
            "/broken",
            get((StatusCode::INTERNAL_SERVER_ERROR, "oops\n")),
        )
        .route("/freeze", get(freeze));

    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    println!("Listening on http://127.0.0.1:8080 (try /, /slow, /broken and /freeze)");
    axum::serve(listener, app).await
}

/// Waits without getting in anyone's way.
async fn slow() -> &'static str {
    sleep(Duration::from_millis(250)).await;
    "sorry for the wait\n"
}

/// Blocks the thread, so nobody gets an answer for 5 seconds.
async fn freeze() -> &'static str {
    thread::sleep(Duration::from_secs(5));
    "back again\n"
}
