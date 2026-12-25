//! Works out where to send requests, from a URL the player types in.

use std::error::Error;
use std::fmt;

/// A URL, split into the parts needed to send a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub path: String,
}

/// Every way a URL can be unusable.
#[derive(Debug, PartialEq, Eq)]
pub enum TargetError {
    NotHttp,
    MissingHost,
    BadPort(String),
}

impl Target {
    /// Turns `http://localhost:8080/health` into its host, port and path.
    ///
    /// The port defaults to 80 and the path to `/`.
    pub fn parse(url: &str) -> Result<Target, TargetError> {
        let rest = url.strip_prefix("http://").ok_or(TargetError::NotHttp)?;

        let (address, path) = match rest.split_once('/') {
            Some((address, path)) => (address, format!("/{path}")),
            None => (rest, String::from("/")),
        };

        let (host, port) = match address.split_once(':') {
            Some((host, port)) => (host, parse_port(port)?),
            None => (address, 80),
        };

        if host.is_empty() {
            return Err(TargetError::MissingHost);
        }

        Ok(Target {
            host: host.to_string(),
            port,
            path,
        })
    }
}

fn parse_port(text: &str) -> Result<u16, TargetError> {
    match text.parse::<u16>() {
        Ok(port) => Ok(port),
        Err(_) => Err(TargetError::BadPort(text.to_string())),
    }
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            TargetError::NotHttp => write!(f, "the URL must start with http://"),
            TargetError::MissingHost => write!(f, "the URL has no host"),
            TargetError::BadPort(text) => write!(f, "'{text}' is not a valid port"),
        }
    }
}

impl Error for TargetError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_full_url() {
        let target = Target::parse("http://localhost:8080/seats/12").unwrap();

        assert_eq!(target.host, "localhost");
        assert_eq!(target.port, 8080);
        assert_eq!(target.path, "/seats/12");
    }

    #[test]
    fn fills_in_the_port_and_path() {
        let target = Target::parse("http://example.com").unwrap();

        assert_eq!(target.port, 80);
        assert_eq!(target.path, "/");
    }

    #[test]
    fn rejects_unusable_urls() {
        assert_eq!(Target::parse("localhost:8080"), Err(TargetError::NotHttp));
        assert_eq!(Target::parse("http://"), Err(TargetError::MissingHost));
        assert_eq!(Target::parse("http://:8080"), Err(TargetError::MissingHost));
        assert_eq!(
            Target::parse("http://localhost:99999"),
            Err(TargetError::BadPort("99999".to_string()))
        );
    }
}
