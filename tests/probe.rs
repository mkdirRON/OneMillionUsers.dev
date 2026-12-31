mod status_line {
    use arena::probe::{ProbeError, parse_status_line};

    #[test]
    fn reads_the_status_code() {
        assert_eq!(parse_status_line("HTTP/1.1 200 OK").unwrap(), 200);
        assert_eq!(parse_status_line("HTTP/1.1 404 Not Found").unwrap(), 404);
    }

    #[test]
    fn the_words_after_the_code_are_optional() {
        assert_eq!(parse_status_line("HTTP/1.1 204").unwrap(), 204);
        assert_eq!(parse_status_line("HTTP/1.1 204\r\n").unwrap(), 204);
    }

    #[test]
    fn rejects_lines_that_are_not_http() {
        for line in ["", "HTTP/1.1", "HTTP/1.1 abc OK", "SMTP 220 ready"] {
            match parse_status_line(line) {
                Err(ProbeError::BadStatusLine(text)) => assert_eq!(text, line),
                other => panic!("for '{line}', expected BadStatusLine but got {other:?}"),
            }
        }
    }
}

mod sending {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::Duration;

    use arena::probe::{ProbeError, probe};
    use arena::target::Target;

    #[test]
    fn returns_the_status() {
        let (target, _) = serve("/", &["HTTP/1.1 404 Not Found\r\n\r\n"]);

        assert_eq!(probe(&target).unwrap().status, 404);
    }

    #[test]
    fn sends_a_valid_request() {
        let (target, requests) = serve("/seats/12", &["HTTP/1.1 200 OK\r\n\r\n"]);
        probe(&target).unwrap();

        let request = requests
            .recv_timeout(Duration::from_secs(3))
            .expect("the test server never received a request");
        assert!(
            request.starts_with("GET /seats/12 HTTP/1.1\r\n"),
            "wrong first line in {request:?}"
        );

        let request = request.to_lowercase();
        assert!(
            request.contains("\r\nhost: 127.0.0.1"),
            "no Host header in {request:?}"
        );
        assert!(
            request.contains("\r\nconnection: close\r\n"),
            "no 'Connection: close' header in {request:?}"
        );
    }

    #[test]
    fn times_the_whole_response() {
        // The server waits 100 ms before each piece, so 200 ms in all.
        let (target, _) = serve("/", &["HTTP/1.1 200 OK\r\n\r\n", "the body"]);

        let latency = probe(&target).unwrap().latency;
        assert!(
            latency >= Duration::from_millis(200),
            "the response took at least 200 ms, but you measured {latency:?}"
        );
    }

    #[test]
    fn reports_a_refused_connection() {
        // Take a free port, then let go of it so that nothing is listening.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = target_for(&listener, "/");
        drop(listener);

        let result = probe(&target);
        assert!(matches!(result, Err(ProbeError::Io(_))), "got {result:?}");
    }

    #[test]
    fn reports_an_answer_that_is_not_http() {
        for answer in ["SMTP 220 ready\r\n", ""] {
            let (target, _) = serve("/", &[answer]);

            let result = probe(&target);
            assert!(
                matches!(result, Err(ProbeError::BadStatusLine(_))),
                "for the answer '{answer}', got {result:?}"
            );
        }
    }

    /// Starts a server that answers one request with `pieces`, waiting 100 ms
    /// before each. The receiver gives you the request it was sent.
    fn serve(path: &str, pieces: &[&'static str]) -> (Target, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = target_for(&listener, path);
        let pieces = pieces.to_vec();
        let (sender, receiver) = mpsc::channel();

        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();

            let mut request = Vec::new();
            let mut chunk = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(count) if count > 0 => request.extend_from_slice(&chunk[..count]),
                    _ => panic!(
                        "the request never finished. It must end with a blank line (\\r\\n\\r\\n), \
                         but the server got {:?}",
                        String::from_utf8_lossy(&request)
                    ),
                }
            }
            // The test may not be interested in the request, which is fine.
            let _ = sender.send(String::from_utf8_lossy(&request).into_owned());

            for piece in pieces {
                thread::sleep(Duration::from_millis(100));
                stream.write_all(piece.as_bytes()).unwrap();
            }
        });

        (target, receiver)
    }

    fn target_for(listener: &TcpListener, path: &str) -> Target {
        Target {
            host: "127.0.0.1".to_string(),
            port: listener.local_addr().unwrap().port(),
            path: path.to_string(),
        }
    }
}
