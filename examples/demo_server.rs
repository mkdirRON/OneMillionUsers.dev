//! Three servers that play The New Enemy, to practise on. They keep everything
//! in memory, so stopping them empties them.
//!
//! Start them with `cargo run --example demo_server`. Add `late` to the end, and
//! each server hears about the others' changes 100 ms after they're confirmed.

use std::collections::{HashMap, HashSet};
use std::env;
use std::io;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::{Method, StatusCode};
use axum::routing::{get, put};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tokio::time::sleep;

/// Everything that is inside something else, and what it's in.
type Links = HashMap<String, HashSet<String>>;

#[derive(Clone)]
struct Server {
    /// Each server's own copy of the links.
    copies: Arc<Vec<Mutex<Links>>>,
    /// The number of this server's copy.
    own: usize,
    late: bool,
}

// One thread does all the work, so blocking it freezes all three servers.
#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let late = env::args().nth(1).as_deref() == Some("late");
    let mut listeners = Vec::new();
    for port in 8080..8083 {
        listeners.push(TcpListener::bind(("127.0.0.1", port)).await?);
        println!("Listening on http://127.0.0.1:{port}");
    }
    println!(
        "Changes reach the other servers {}",
        if late { "100 ms late" } else { "on time" }
    );
    start(listeners, late).join_all().await;
    Ok(())
}

/// Starts a server for each listener.
pub fn start(listeners: Vec<TcpListener>, late: bool) -> JoinSet<io::Result<()>> {
    let copies = Arc::new(listeners.iter().map(|_| Mutex::default()).collect());
    let servers = listeners.into_iter().enumerate().map(|(own, listener)| {
        let copies = Arc::clone(&copies);
        let app = Router::new()
            .route("/groups/{group}/members/{who}", put(member).delete(member))
            .route(
                "/folders/{folder}/viewers/{who}",
                put(viewer).delete(viewer),
            )
            .route("/folders/{folder}/files/{file}", put(place))
            .route("/check", get(check))
            .route("/freeze", get(freeze))
            .with_state(Server { copies, own, late });
        async { axum::serve(listener, app).await }
    });
    servers.collect()
}

type Names = Path<(String, String)>;

async fn member(server: State<Server>, method: Method, Path((group, who)): Names) -> StatusCode {
    change(server, method, who, format!("group:{group}")).await
}

async fn viewer(server: State<Server>, method: Method, Path((folder, who)): Names) -> StatusCode {
    change(server, method, who, format!("folder:{folder}")).await
}

async fn place(server: State<Server>, method: Method, Path((folder, file)): Names) -> StatusCode {
    change(
        server,
        method,
        format!("file:{file}"),
        format!("folder:{folder}"),
    )
    .await
}

/// Puts `thing` in `holder`, or takes it out.
async fn change(
    State(Server { copies, own, late }): State<Server>,
    method: Method,
    thing: String,
    holder: String,
) -> StatusCode {
    let update = move |copy: &Mutex<Links>| {
        let mut links = copy.lock().unwrap();
        let holders = links.entry(thing.clone()).or_default();
        // A file is only ever in one folder.
        if thing.starts_with("file:") {
            holders.clear();
        }
        if method == Method::PUT {
            holders.insert(holder.clone());
        } else {
            holders.remove(&holder);
        }
    };

    update(&copies[own]);
    let others = async move {
        if late {
            sleep(Duration::from_millis(100)).await;
        }
        for (_, copy) in copies.iter().enumerate().filter(|(i, _)| *i != own) {
            update(copy);
        }
    };
    // Confirming before the others know is exactly the mistake to catch.
    if late {
        tokio::spawn(others);
    } else {
        others.await;
    }
    StatusCode::NO_CONTENT
}

async fn check(
    State(server): State<Server>,
    RawQuery(query): RawQuery,
) -> Result<String, StatusCode> {
    let query = query.unwrap_or_default();
    let (person, file) = query
        .strip_prefix("person=")
        .and_then(|names| names.split_once("&file="))
        .ok_or(StatusCode::BAD_REQUEST)?;

    let links = server.copies[server.own].lock().unwrap();
    let nowhere = HashSet::new();
    let holders = |thing: &str| links.get(thing).unwrap_or(&nowhere);
    let folders = holders(&format!("file:{file}"));
    let mut inside = vec![format!("person:{person}")];
    let mut allowed = false;
    while let Some(thing) = inside.pop() {
        allowed |= folders.contains(&thing);
        inside.extend(holders(&thing).iter().cloned());
    }
    Ok(format!("{{\"allowed\": {allowed}}}\n"))
}

/// Blocks the thread, so nobody gets an answer for 5 seconds.
async fn freeze() -> &'static str {
    thread::sleep(Duration::from_secs(5));
    "back again\n"
}
