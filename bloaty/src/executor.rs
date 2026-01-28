//! Executors take arguments and run them through Bloaty, capturing the outputs.
//!
//! See [`Executor`] for more information.

use std::{
    ffi::OsStr,
    fmt::{Debug, Display},
    path::PathBuf,
};

use thiserror::Error;

/// Each implementor represents a way of invoking `bloaty` with some given arguments.
pub trait Executor {
    type Error: Debug + From<crate::data::DataError>;

    /// Execute Bloaty with the supplied arguments.
    ///
    /// Note that this does not include the name of Bloaty as the first argument -
    /// if `argv[0]` is expected to be the program name, that must be added by the
    /// implementor.
    fn run(&self, args: &[&OsStr]) -> Result<ExecutedOutput, Self::Error>;
}

/// Raw output captured from Bloaty.
#[derive(Debug, Clone)]
pub struct ExecutedOutput {
    pub stdout: String,
    pub stderr: String,
}

/// Run Bloaty using a subprocess by invoking the `bloaty` command (with a specified path).
#[derive(Debug, Clone)]
pub struct Command {
    executable_path: PathBuf,
}

impl Command {
    /// Create a new command-based runner, specifying a path to the `bloaty` executable.
    ///
    /// Note that this can just be the name of the executable if it is in your `PATH`.
    pub fn new(executable_path: PathBuf) -> Self {
        Self { executable_path }
    }
}

impl Executor for Command {
    type Error = CommandError;

    fn run(&self, args: &[&OsStr]) -> Result<ExecutedOutput, Self::Error> {
        let output = std::process::Command::new(&self.executable_path)
            .args(args)
            .output()?;
        let stdout = String::from_utf8(output.stdout).ok();
        let stderr = String::from_utf8(output.stderr).ok();
        if !output.status.success() {
            return Err(CommandError::CommandFailed {
                status: output.status,
                stdout,
                stderr,
            });
        }
        let stdout = stdout.ok_or(CommandError::InvalidOutput)?;
        let stderr = stderr.ok_or(CommandError::InvalidOutput)?;
        Ok(ExecutedOutput { stdout, stderr })
    }
}

/// Errors encountered when invoking Bloaty as a command.
#[derive(Debug, Error)]
pub enum CommandError {
    /// Failed to parse data.
    Data(
        #[from]
        #[source]
        crate::data::DataError,
    ),
    /// Could not run the `bloaty` command with the specified path.
    ///
    /// This may indicate issues with the `PATH` environment variable, or an incorrect path to the
    /// executable (or filesystem issues such as incorrect permissions).
    Io(
        #[from]
        #[source]
        std::io::Error,
    ),
    /// The `bloaty` command exited with a non-zero exit code.
    ///
    /// Stdout and stderr may be present if they were valid UTF-8.
    CommandFailed {
        status: std::process::ExitStatus,
        stdout: Option<String>,
        stderr: Option<String>,
    },
    /// Bloaty produced output that was not UTF-8.
    InvalidOutput,
    /// The secondary[^1] stream contained output that was unexpected.
    ///
    /// [^1]: Typically stderr, but may be stdout under some circumstances.
    NotEmpty(String),
}

impl Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Data(e) => <crate::data::DataError as Display>::fmt(e, f),
            Self::Io(e) => write!(f, "failed to run command: {e}"),
            Self::CommandFailed {
                status,
                stdout,
                stderr,
            } => {
                if let Some(code) = status.code() {
                    write!(f, "bloaty command failed with exit code {code}")?;
                } else {
                    write!(f, "bloaty command failed")?;
                }

                if let Some(out) = stdout {
                    if !out.is_empty() {
                        write!(f, "\nstdout:\n{out}")?;
                    }
                } else {
                    write!(f, "\nstdout was not valid UTF-8")?;
                }

                if let Some(err) = stderr {
                    if !err.is_empty() {
                        write!(f, "\nstderr:\n{err}")?;
                    }
                } else {
                    write!(f, "\nstderr was not valid UTF-8")?;
                }
                Ok(())
            }
            Self::InvalidOutput => write!(f, "bloaty produced non-UTF-8 output"),
            Self::NotEmpty(data) => write!(f, "stream unexpectedly had data: {data}"),
        }
    }
}

#[cfg(feature = "static")]
pub use static_impl::{Static, StaticError};

#[cfg(feature = "static")]
mod static_impl {
    use std::ffi::CString;

    use os_str_bytes::OsStrBytes;
    use thiserror::Error;

    use super::{ExecutedOutput, Executor};

    /// Run Bloaty using the statically-linked library.
    #[derive(Debug, Clone, Default)]
    pub struct Static;

    impl Executor for Static {
        type Error = StaticError;

        fn run(&self, args: &[&std::ffi::OsStr]) -> Result<ExecutedOutput, Self::Error> {
            let mut args = std::iter::once(CString::new("bloaty"))
                .chain(args.iter().map(|s| CString::new(s.to_io_bytes().unwrap())))
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            let (stdout, stderr) = bloatviz_bloaty_sys::run_bloaty_args(&mut args)?;
            Ok(ExecutedOutput { stdout, stderr })
        }
    }

    /// Errors encountered when using Bloaty as a library.
    #[derive(Debug, Error)]
    pub enum StaticError {
        /// Failed to parse data.
        #[error(transparent)]
        Data(#[from] crate::data::DataError),
        /// Bloaty did not run successfully.
        #[error(transparent)]
        Run(#[from] bloatviz_bloaty_sys::RunError),
    }
}
