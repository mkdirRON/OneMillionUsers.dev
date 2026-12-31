use std::env;
use std::error::Error;
use std::process::ExitCode;

use arena::probe::{client, probe};

#[tokio::main]
async fn main() -> ExitCode {
    let Some(url) = env::args().nth(1) else {
        eprintln!("usage: arena <url>");
        return ExitCode::FAILURE;
    };

    match run(&url).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // The top error only says that the request failed. The reason is underneath.
            let mut reason: &dyn Error = &error;
            while let Some(source) = reason.source() {
                reason = source;
            }
            eprintln!("error: {error}: {reason}");
            ExitCode::FAILURE
        }
    }
}

async fn run(url: &str) -> reqwest::Result<()> {
    let result = probe(&client()?, url).await?;
    println!("{} in {:.2?}", result.status, result.latency);
    Ok(())
}
