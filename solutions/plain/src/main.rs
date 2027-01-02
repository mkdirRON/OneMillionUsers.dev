//! A plain solution to The New Enemy: one Postgres database, and a small app
//! that asks it everything. There are no copies that could be out of date, so
//! its answers are always right. The question is how far that gets you.

use std::env;
use std::io;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use deadpool_postgres::tokio_postgres::{NoTls, Row};
use deadpool_postgres::{Config, Pool, PoolConfig, PoolError, Runtime, Timeouts};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

/// Collects everyone this person counts as: themselves, their groups, the
/// groups that those are in, and so on. Then looks for any of them among the
/// viewers of the file's folder.
const CHECK: &str = "
    WITH RECURSIVE counts_as(who) AS (
        SELECT 'person:' || $1::text
        UNION
        SELECT 'group:' || in_group FROM members JOIN counts_as USING (who)
    )
    SELECT EXISTS (
        SELECT FROM files JOIN viewers USING (folder) JOIN counts_as USING (who)
        WHERE file = $2
    )";

#[tokio::main]
async fn main() -> io::Result<()> {
    let config = Config {
        url: Some(env::var("DATABASE_URL").expect("DATABASE_URL should be set")),
        // Users give up after a second, so nobody waits for a free connection
        // longer than half of that. Without a limit, everyone at the front of a
        // long queue is about to give up. After a database crash, each of them
        // would start to open a new connection and leave before it's ready, and
        // we'd never get going again.
        pool: Some(PoolConfig {
            timeouts: Timeouts::wait_millis(500),
            ..PoolConfig::default()
        }),
        ..Config::default()
    };
    let db = config
        .create_pool(Some(Runtime::Tokio1), NoTls)
        .expect("DATABASE_URL should be valid");

    // Runs a statement with the two names in the path, and answers once
    // Postgres has it safely on disk.
    let change = |sql: &'static str| {
        async move |State(db): State<Pool>, Path((holder, thing)): Path<(String, String)>| {
            let done = ask(&db, sql, &holder, &thing).await;
            done.map(|_| StatusCode::NO_CONTENT)
        }
    };
    let app = Router::new()
        .route(
            "/groups/{group}/members/{who}",
            put(change(
                "INSERT INTO members (in_group, who) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            ))
            .delete(change(
                "DELETE FROM members WHERE in_group = $1 AND who = $2",
            )),
        )
        .route(
            "/folders/{folder}/viewers/{who}",
            put(change(
                "INSERT INTO viewers (folder, who) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            ))
            .delete(change("DELETE FROM viewers WHERE folder = $1 AND who = $2")),
        )
        .route(
            "/folders/{folder}/files/{file}",
            put(change(
                "INSERT INTO files (folder, file) VALUES ($1, $2)
                 ON CONFLICT (file) DO UPDATE SET folder = excluded.folder",
            )),
        )
        .route("/check", get(check))
        .route("/health", get(health))
        .with_state(db);

    let listener = TcpListener::bind("0.0.0.0:8080").await?;
    axum::serve(listener, app).await
}

#[derive(Deserialize)]
struct Question {
    person: String,
    file: String,
}

#[derive(Serialize)]
struct Answer {
    allowed: bool,
}

async fn check(
    State(db): State<Pool>,
    Query(question): Query<Question>,
) -> Result<Json<Answer>, StatusCode> {
    let rows = ask(&db, CHECK, &question.person, &question.file).await?;
    Ok(Json(Answer {
        allowed: rows[0].get(0),
    }))
}

/// Ready as soon as the database is.
async fn health(State(db): State<Pool>) -> Result<(), StatusCode> {
    db.get().await.map(|_| ()).map_err(unsure)
}

async fn ask(db: &Pool, sql: &str, first: &str, second: &str) -> Result<Vec<Row>, StatusCode> {
    let rows = async {
        let db = db.get().await?;
        let statement = db.prepare_cached(sql).await?;
        Ok(db.query(&statement, &[&first, &second]).await?)
    };
    rows.await.map_err(unsure)
}

/// The contract says: when in doubt, don't guess.
fn unsure(error: PoolError) -> StatusCode {
    eprintln!("{error:?}");
    StatusCode::SERVICE_UNAVAILABLE
}
