use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use clap::Parser;
use rdu::cli::{Args, run};

fn main() -> ExitCode {
    let args = Args::parse();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let result = run(&args, &mut out).and_then(|()| out.flush().map_err(|e| e.to_string()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // A closed pipe (e.g. `rdu | head`) is not an error worth reporting.
        Err(e) if e.contains("Broken pipe") || e.contains("pipe is being closed") => {
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rdu: {e}");
            ExitCode::FAILURE
        }
    }
}
