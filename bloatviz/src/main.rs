//! The `bloatviz` command-line tool.

use bloatviz::cli::Args;

fn main() {
    let args = Args::parse();
    if let Err(e) = args.run() {
        eprintln!("{e}");
        match std::env::var("BV_ERROR") {
            Err(_) => eprintln!("(run with BV_ERROR=1 for more output)"),
            Ok(s) if s.is_empty() || s == "0" => eprintln!("(run with BV_ERROR=1 for more output)"),
            Ok(_) => {
                eprintln!("{e:#?}")
            }
        }
        std::process::exit(1);
    }
}
