//! Errors that can be encountered during execution.
use thiserror::Error;

/// Any error encountered while trying to run Bloaty.
///
/// ### Note:
///
/// Most of these errors _should not_ ever be encountered, and should be
/// considered bugs.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RunError {
    /// Failed to set the data-extraction callback.
    ///
    /// This should never occur during usage of the library and should be
    /// considered a bug with `bloaty-sys`.
    #[error("could not set callback: expected 0, found {}", .0)]
    SetCallback(i32),
    /// Failed to acquire the lock around Bloaty's output.
    ///
    /// This *shouldn't* every occur (even if the C++ behaves unexpectedly),
    /// so should be considered a bug with `bloaty-sys`.
    #[error("could not access bloaty's output")]
    DataLock,
    /// Bloaty did not create any output.
    ///
    /// This should never occur (all C++ code paths that reach this check
    /// should have written their output), so should be considered a bug
    /// with `bloaty-sys`.
    #[error("bloaty did not produce any output")]
    MissingData,
    /// The data-extraction callback failed to acquire the lock around Bloaty's
    /// output.
    ///
    /// This should not be possible and should be considered a bug.
    #[error("callback could not set bloaty's output")]
    CallbackLock,
    /// The data-extraction callback was given a null pointer.
    ///
    /// This should not be possible and should be considered a bug.
    #[error("invalid argument to callback")]
    NullPointer,
    /// An error during normal execution of Bloaty.
    #[error(transparent)]
    Run(#[from] BloatyError),
}

/// An error occurred while executing Bloaty.
///
/// This is most likely due to specifying an incorrect path or other
/// filesystem-related mistakes.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum BloatyError {
    /// Bloaty could not parse the generated command-line arguments.
    #[error("options should be parsable:\n{}", .0)]
    ParseOptions(String),
    /// Bloaty failed to execute using the given arguments.
    ///
    /// This can be caused (among other things) by incorrect paths,
    /// permission errors or anything else that could cause the corresponding
    /// command to fail when manually run.
    #[error("bloaty could not run:\n{}", .0)]
    Run(String),
    /// Bloaty produced output that was not UTF-8.
    #[error("bloaty produced non-UTF-8 output")]
    InvalidOutput,
}
