use std::path::Path;

use thiserror::Error;

/// Used to prevent large fields from cluttering up Debug formatting.
#[derive(Clone)]
pub(crate) struct DebugIgnore<T>(pub(crate) T);

impl<T> std::fmt::Debug for DebugIgnore<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("..")
    }
}

impl<T> std::ops::Deref for DebugIgnore<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> std::ops::DerefMut for DebugIgnore<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Extracts the "filename" from a path (without extension)
///
/// e.g. `~/.cargo/config.toml` -> `config`
///
/// Can be replaced with [std::path::Path::file_prefix] when stable
pub(crate) fn bare_name(path: &Path) -> Result<&str, BareError> {
    path.file_name()
        .ok_or(BareError::MissingName)?
        .to_str()
        .unwrap_or("out")
        .split('.')
        .next()
        .ok_or(BareError::Empty)
}

/// Counts the number of "special" characters in a string
pub(crate) fn special_characters(s: &str) -> usize {
    s.chars()
        .filter(|c| c.is_ascii_punctuation() || c.is_control() || c.is_ascii_digit())
        .count()
}

#[derive(Debug, Error)]
pub enum BareError {
    #[error("must be a file, so cannot end in '..'")]
    MissingName,
    #[error("filename cannot be empty")]
    Empty,
}
