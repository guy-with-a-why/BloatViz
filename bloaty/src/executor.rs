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
    /// What goes wrong when running Bloaty or parsing its output.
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
    /// Everything Bloaty wrote to stdout.
    pub stdout: String,
    /// Everything Bloaty wrote to stderr.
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
        /// How the command exited.
        status: std::process::ExitStatus,
        /// The command's stdout, if it was UTF-8.
        stdout: Option<String>,
        /// The command's stderr, if it was UTF-8.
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
