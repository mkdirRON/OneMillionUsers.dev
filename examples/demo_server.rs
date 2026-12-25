//! A small API to practise on. Start it with `cargo run --example demo_server`.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:8080")?;
    println!("Listening on http://localhost:8080 (try /, /slow and /broken)");

    for stream in listener.incoming() {
        let stream = stream?;
        thread::spawn(move || {
            if let Err(error) = answer(stream) {
                eprintln!("connection failed: {error}");
            }
        });
    }
    Ok(())
}

fn answer(mut stream: TcpStream) -> io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    // Read the headers too, up to the blank line that ends them.
    for line in lines {
        if line?.is_empty() {
            break;
        }
    }

    let (status, body) = match request.split_whitespace().nth(1) {
        Some("/") => ("200 OK", "hello\n"),
        Some("/slow") => {
            thread::sleep(Duration::from_millis(250));
            ("200 OK", "sorry for the wait\n")
        }
        Some("/broken") => ("500 Internal Server Error", "oops\n"),
        _ => ("404 Not Found", "nothing here\n"),
    };

    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
