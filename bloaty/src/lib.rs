//! Rust API to invoke bloaty and capture the output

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

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        ffi::{OsStr, OsString},
    };

    use super::*;
    use crate::{
        data::DataError,
        executor::{ExecutedOutput, Executor},
    };

    struct Fake {
        stdout: &'static str,
        stderr: &'static str,
        seen: RefCell<Vec<OsString>>,
    }

    impl Fake {
        fn new(stdout: &'static str, stderr: &'static str) -> Self {
            Self {
                stdout,
                stderr,
                seen: RefCell::default(),
            }
        }
    }

    impl Executor for &Fake {
        type Error = DataError;

        fn run(&self, args: &[&OsStr]) -> Result<ExecutedOutput, DataError> {
            *self.seen.borrow_mut() = args.iter().map(|a| a.to_os_string()).collect();
            Ok(ExecutedOutput {
                stdout: self.stdout.to_owned(),
                stderr: self.stderr.to_owned(),
            })
        }
    }

    fn tsv_args() -> Args {
        let mut args = Args::new("app".into());
        args.with_source(InfoSource::Symbols).tsv();
        args
    }

    #[test]
    fn tsv_output_is_parsed() {
        let stdout = "symbols\tvmsize\tfilesize\nmain\t10\t20\n";
        let fake = Fake::new(stdout, "");
        let args = tsv_args();
        let Analysis::Data { raw, data } = run(&args, &fake).unwrap() else {
            panic!("expected parsed data");
        };
        assert_eq!(*fake.seen.borrow(), args.as_args());
        assert_eq!(raw, stdout);
        let row = data.iter().next().unwrap();
        assert_eq!(row.get(InfoSource::Symbols), Some("main"));
    }

    #[test]
    fn normal_output_stays_raw() {
        let fake = Fake::new("    FILE SIZE ...\n", "");
        let analysis = run(&Args::new("app".into()), &fake).unwrap();
        assert!(matches!(analysis, Analysis::Raw(ref s) if s == "    FILE SIZE ...\n"));
    }

    #[test]
    fn csv_output_stays_raw() {
        let csv = "symbols,vmsize,filesize\nmain,10,20\n";
        let fake = Fake::new(csv, "");
        let mut args = Args::new("app".into());
        args.csv();
        let analysis = run(&args, &fake).unwrap();
        assert!(matches!(analysis, Analysis::Raw(ref s) if s == csv));
    }

    #[test]
    fn any_stderr_is_an_error() {
        let fake = Fake::new("partial\n", "bloaty: unknown file type\n");
        let analysis = run(&tsv_args(), &fake).unwrap();
        let Analysis::Error { out, err } = analysis else {
            panic!("expected an error");
        };
        assert_eq!(out, "partial\n");
        assert_eq!(err, "bloaty: unknown file type\n");
    }

    #[test]
    fn bad_tsv_fails_to_parse() {
        let fake = Fake::new("symbols\tvmsize\tfilesize\nmain\t10\n", "");
        let err = run(&tsv_args(), &fake).unwrap_err();
        assert!(matches!(err, DataError::MismatchedLength(3, 2)));
    }
}
