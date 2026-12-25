use std::env;
use std::error::Error;
use std::process::ExitCode;

use arena::probe::probe;
use arena::target::Target;

fn main() -> ExitCode {
    let Some(url) = env::args().nth(1) else {
        eprintln!("usage: arena <url>");
        return ExitCode::FAILURE;
    };

    match run(&url) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(url: &str) -> Result<(), Box<dyn Error>> {
    let target = Target::parse(url)?;
    let result = probe(&target)?;
    println!("{} in {:.2?}", result.status, result.latency);
    Ok(())
}
