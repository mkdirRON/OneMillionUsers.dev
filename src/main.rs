use std::env;
use std::num::NonZeroU32;
use std::process::ExitCode;

use arena::load::{Report, run};
use arena::probe::{cause, client, probe};

#[tokio::main]
async fn main() -> ExitCode {
    let Some((url, rate, seconds)) = arguments() else {
        eprintln!("usage: arena <url> <requests per second> <seconds>");
        return ExitCode::FAILURE;
    };

    match measure(&url, rate, seconds).await {
        Ok(report) => {
            print(&report);
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn arguments() -> Option<(String, NonZeroU32, NonZeroU32)> {
    let mut words = env::args().skip(1);
    Some((
        words.next()?,
        words.next()?.parse().ok()?,
        words.next()?.parse().ok()?,
    ))
}

async fn measure(url: &str, rate: NonZeroU32, seconds: NonZeroU32) -> Result<Report, String> {
    let client = client().map_err(|error| error.to_string())?;
    // Try once first, so that a typing mistake shows up now and not after the whole run.
    probe(&client, url)
        .await
        .map_err(|error| format!("{url} didn't answer: {}", cause(&error)))?;

    println!("Sending {rate} requests a second for {seconds} s...");
    run(&client, url, rate, seconds)
        .await
        .map_err(|problem| format!("This run doesn't count: {problem}"))
}

fn print(report: &Report) {
    let (succeeded, failed) = (report.succeeded.len(), report.failures());
    let share = 100.0 * failed as f64 / (succeeded + failed) as f64;
    println!("{succeeded} succeeded, {failed} failed ({share:.1}%)");
    for (reason, count) in &report.failed {
        println!("  {count} x {reason}");
    }
    for percent in [50, 99] {
        match report.within(percent) {
            Some(time) => println!("{percent}% succeeded within {time:.1?}"),
            None => println!("Fewer than {percent}% succeeded at all"),
        }
    }
    println!(
        "We sent every request within {:.1?} of its time",
        report.lag
    );
}
