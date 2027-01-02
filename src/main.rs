use std::env;
use std::num::NonZeroU32;
use std::process::ExitCode;

use arena::load::Report;
use arena::new_enemy::audit::{Answer, Mistakes};
use arena::new_enemy::play;
use arena::new_enemy::world::{LEVELS, World};

#[tokio::main]
async fn main() -> ExitCode {
    let Some((rate, seconds, servers)) = arguments() else {
        eprintln!("usage: arena <requests per second> <seconds> <server>...");
        return ExitCode::FAILURE;
    };

    println!("Loading the starting data, then sending {rate} requests a second for {seconds} s...");
    match play(&World::new(LEVELS), &servers, rate, seconds).await {
        Ok((report, mistakes)) => {
            print_report(&report);
            match mistakes {
                Some(mistakes) => print_mistakes(&mistakes, &servers),
                None => println!("No leaks and no lockouts"),
            }
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn arguments() -> Option<(NonZeroU32, NonZeroU32, Vec<String>)> {
    let mut words = env::args().skip(1);
    let rate = words.next()?.parse().ok()?;
    let seconds = words.next()?.parse().ok()?;
    let servers: Vec<_> = words.collect();
    (!servers.is_empty()).then_some((rate, seconds, servers))
}

fn print_report(report: &Report) {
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

fn print_mistakes(mistakes: &Mistakes, servers: &[String]) {
    let Mistakes {
        first,
        missed,
        leaks,
        lockouts,
    } = mistakes;
    println!("The system broke. Leaks: {leaks}, lockouts: {lockouts}. The first one:");
    let (_, path) = first.request.parts();
    let answer = match first.answer {
        Some(Answer::Allowed(true)) => "yes",
        _ => "no",
    };
    println!("  {}{path} said {answer},", servers[first.server]);
    match missed {
        Some(change) => {
            let (method, path) = change.request.parts();
            let after = first.sent - change.ended;
            println!("  {after:.1?} after {method} {path} was confirmed");
        }
        None => println!("  which was never right"),
    }
}
