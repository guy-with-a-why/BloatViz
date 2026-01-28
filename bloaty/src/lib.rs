//! Rust API to invoke bloaty and capture the ouptut

#![cfg_attr(docsrs, feature(doc_auto_cfg))]

mod analyzer;
pub mod data;
pub mod early_exit;
pub mod executor;

pub use analyzer::*;

/// Run arguments using an [executor][executor::Executor] and process the output.
pub fn run<E: executor::Executor>(
    args: &Args,
    executor: E,
) -> Result<Analysis, <E as executor::Executor>::Error> {
    use std::ffi::OsString;

    use crate::data::Data;

    let exec_args = args.as_args();
    let exec_args = exec_args
        .iter()
        .map(OsString::as_os_str)
        .collect::<Vec<_>>();
    let out = executor.run(&exec_args)?;

    if !out.stderr.is_empty() {
        return Ok(Analysis::Error {
            out: out.stdout,
            err: out.stderr,
        });
    }

    Ok(match args.mode {
        Mode::Normal => Analysis::Raw(out.stdout),
        Mode::Csv => Analysis::Raw(out.stdout),
        Mode::Tsv => {
            let all_lines = out.stdout.lines().map(|l| l.split('\t').collect());
            Analysis::Data {
                raw: out.stdout.clone(),
                data: Data::parse(all_lines)?,
            }
        }
    })
}
