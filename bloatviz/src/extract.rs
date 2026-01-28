use std::path::Path;

use bloatviz_bloaty::{Analysis, InfoSource, data::Data};
use tap::Pipe;
use thiserror::Error;

use crate::generate::BloatyItem;

/// Uses the Bloaty binary (or library) to get information about a target.
#[derive(Debug, Clone)]
pub struct Extractor<'a> {
    bloaty_path: Option<&'a Path>,
    binary: &'a Path,
    debug_file: Option<&'a Path>,
    source: InfoSource,
}

impl<'a> Extractor<'a> {
    /// Creates a new [`Extractor`] specifying, at a minimum, the target binary and the desired information source.
    #[must_use = "extraction only occurs when `extract_to_string(..)` or `extract_to_path(..)` is called"]
    pub fn new(bloaty_path: Option<&'a Path>, binary: &'a Path, source: InfoSource) -> Self {
        Self {
            bloaty_path,
            binary,
            debug_file: None,
            source,
        }
    }

    /// Sets the file to read debug information from.
    ///
    /// This is mostly useful when analyzing a stripped binary.
    pub fn set_debug_file(&mut self, debug_file: &'a Path) {
        self.debug_file = Some(debug_file);
    }

    /// Get Bloaty's output.
    ///
    /// If an explicit path to the Bloaty executable has been specified (with the `--bloaty-path`
    /// argument), then that will be used.
    ///
    /// Otherwise, the behaviour of this function depends on whether the `static` feature is enabled:
    /// * If it is, then the statically-linked library will be used.
    /// * If it is not, then the command `bloaty` will be used. You must ensure that a local copy of
    ///   the Bloaty binary is in your `PATH`, otherwise an error will be returned.
    pub fn extract(&self) -> Result<Analysis, ExtractError> {
        use bloatviz_bloaty::{executor::*, run};

        let mut args = bloatviz_bloaty::Args::new(self.binary.to_owned());
        let args = &*args
            .no_limit()
            .with_source(self.source)
            .pipe(|b| {
                if let Some(debug_file) = self.debug_file {
                    b.with_debug_file(debug_file.to_owned())
                } else {
                    b
                }
            })
            .tsv();

        match self.bloaty_path {
            #[cfg(feature = "static")]
            None => run(args, Static).map_err(ExtractError::Static),
            #[cfg(not(feature = "static"))]
            None => run(args, Command::new("bloaty".into())).map_err(ExtractError::Command),
            Some(p) => {
                if !p.is_file() {
                    return Err(ExtractError::BloatyNotFile);
                }
                run(args, Command::new(p.to_owned())).map_err(ExtractError::Command)
            }
        }
    }

    /// Converts structured Bloaty data into items that can be loaded into a tree.
    pub fn parse<'b>(&self, data: &'b Data) -> Result<Vec<BloatyItem<'b>>, ExtractError> {
        data.into_iter()
            .map(|row| {
                let size = row.size();
                let name = row.get(self.source).ok_or(ExtractError::MissingSource)?;
                Ok(BloatyItem {
                    name,
                    vmsize: size.vm,
                    filesize: size.file,
                })
            })
            .collect()
    }
}

/// An error occurred while getting information from Bloaty.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ExtractError {
    #[cfg(feature = "static")]
    #[error(transparent)]
    Static(bloatviz_bloaty::executor::StaticError),
    #[error(transparent)]
    Command(bloatviz_bloaty::executor::CommandError),
    /// Specified path to Bloaty executable did not point to a file.
    #[error("specified bloaty was not a file")]
    BloatyNotFile,
    /// A line was missing a VM size.
    ///
    /// As we do not exclude it (and it defaults to included), this indicates
    /// an issue with Bloaty.
    #[error("line was missing vmsize")]
    MissingVMSize,
    /// A line was missing a file size.
    ///
    /// As we do not exclude it (and it defaults to included), this indicates
    /// an issue with Bloaty.
    #[error("line was missing filesize")]
    MissingFileSize,
    /// A line was missing information about its source.
    ///
    /// As all items reported by Bloaty must include at least one source,
    /// this indicates an issue with Bloaty.
    #[error("line was missing source")]
    MissingSource,
}
