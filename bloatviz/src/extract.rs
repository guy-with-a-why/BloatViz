//! Runs Bloaty on a binary and reads the rows it reports.

use std::{
    borrow::Cow,
    collections::{HashMap, hash_map::Entry},
    path::{Path, PathBuf},
};

use bloatviz_bloaty::{Analysis, InfoSource, data::Data, executor::CommandError};
use tap::Pipe;
use thiserror::Error;

use crate::generate::BloatyItem;

const GET_BLOATY: &str = "run `just bloaty` in a BloatViz checkout, then point BLOATY_PATH or --bloaty-path at its target/bloaty/build/bloaty";

/// Uses the Bloaty binary to get information about a target.
#[derive(Debug, Clone)]
pub struct Extractor<'a> {
    bloaty_path: Option<&'a Path>,
    binary: &'a Path,
    debug_file: Option<&'a Path>,
    source: InfoSource,
    extra_sources: Vec<InfoSource>,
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
            extra_sources: Vec::new(),
        }
    }

    /// Asks Bloaty to break each row down by `source` as well, after the main source.
    pub fn add_source(&mut self, source: InfoSource) {
        self.extra_sources.push(source);
    }

    /// Sets the file to read debug information from.
    ///
    /// This is mostly useful when analyzing a stripped binary.
    pub fn set_debug_file(&mut self, debug_file: &'a Path) {
        self.debug_file = Some(debug_file);
    }

    /// Get Bloaty's output.
    ///
    /// Runs the executable given with `--bloaty-path` (or `BLOATY_PATH`), or else `bloaty` from
    /// `PATH`.
    pub fn extract(&self) -> Result<Analysis, ExtractError> {
        use bloatviz_bloaty::{executor::Command, run};

        let mut args = bloatviz_bloaty::Args::new(self.binary.to_owned());
        let args = &*args
            .no_limit()
            .with_source(self.source)
            .pipe(|b| {
                for &source in &self.extra_sources {
                    b.with_source(source);
                }
                b
            })
            .pipe(|b| {
                if let Some(debug_file) = self.debug_file {
                    b.with_debug_file(debug_file.to_owned())
                } else {
                    b
                }
            })
            .tsv();

        match self.bloaty_path {
            None => run(args, Command::new("bloaty".into())).map_err(not_found_or_command),
            Some(p) => {
                if !p.is_file() {
                    return Err(ExtractError::BloatyNotFile(p.to_owned()));
                }
                run(args, Command::new(p.to_owned())).map_err(ExtractError::Command)
            }
        }
    }

    /// Converts structured Bloaty data into items that can be loaded into a tree.
    ///
    /// Items with the same name become one item, with their sizes added up.
    pub fn parse<'b>(&self, data: &'b Data) -> Result<Vec<BloatyItem<'b>>, ExtractError> {
        let reads_symbols = matches!(
            self.source,
            InfoSource::Symbols | InfoSource::ShortSymbols | InfoSource::FullSymbols
        );
        let items = data
            .into_iter()
            .map(|row| {
                let size = row.size();
                let name = row.get(self.source).ok_or(ExtractError::MissingSource)?;
                Ok(BloatyItem {
                    name: if reads_symbols {
                        crate::legacy::clean(name)
                    } else {
                        name.into()
                    },
                    vmsize: size.vm,
                    filesize: size.file,
                })
            })
            .collect::<Result<Vec<_>, ExtractError>>()?;
        Ok(merge(items))
    }
}

fn merge(items: Vec<BloatyItem<'_>>) -> Vec<BloatyItem<'_>> {
    let mut merged: Vec<BloatyItem> = Vec::with_capacity(items.len());
    let mut index: HashMap<Cow<str>, usize> = HashMap::with_capacity(items.len());
    for item in items {
        match index.entry(item.name.clone()) {
            Entry::Occupied(seen) => {
                let seen = &mut merged[*seen.get()];
                seen.vmsize += item.vmsize;
                seen.filesize += item.filesize;
            }
            Entry::Vacant(slot) => {
                slot.insert(merged.len());
                merged.push(item);
            }
        }
    }
    merged
}

/// An error occurred while getting information from Bloaty.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ExtractError {
    /// Running Bloaty failed.
    #[error(transparent)]
    Command(CommandError),
    /// No `bloaty` on `PATH`, and no path given for one.
    #[error("couldn't find `bloaty` on PATH\nhelp: {}", GET_BLOATY)]
    BloatyNotFound,
    /// The path given for the Bloaty executable isn't a file.
    #[error("bloaty path '{}' isn't a file\nhelp: {}", .0.display(), GET_BLOATY)]
    BloatyNotFile(PathBuf),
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

fn not_found_or_command(e: CommandError) -> ExtractError {
    match e {
        CommandError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
            ExtractError::BloatyNotFound
        }
        other => ExtractError::Command(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(rows: &[&str]) -> Vec<(String, usize, usize)> {
        parse_from(InfoSource::Symbols, rows)
    }

    fn parse_from(source: InfoSource, rows: &[&str]) -> Vec<(String, usize, usize)> {
        let data = Data::parse(rows.iter().map(|row| row.split('\t').collect())).unwrap();
        Extractor::new(None, Path::new("bin"), source)
            .parse(&data)
            .unwrap()
            .into_iter()
            .map(|item| (item.name.into_owned(), item.vmsize, item.filesize))
            .collect()
    }

    #[test]
    fn items_with_the_same_name_add_up() {
        let items = parse(&[
            "symbols\tvmsize\tfilesize",
            "a::f\t10\t8",
            "b::g\t5\t5",
            "a::f\t20\t2",
        ]);
        assert_eq!(
            items,
            [("a::f".to_owned(), 30, 10), ("b::g".to_owned(), 5, 5)]
        );
    }

    #[test]
    fn symbol_sources_read_legacy_names() {
        let row =
            "_$LT$m..Wrap$LT$T$GT$$u20$as$u20$core..fmt..Display$GT$::fmt::h0123456789abcdef\t1\t1";
        for source in [InfoSource::ShortSymbols, InfoSource::FullSymbols] {
            let header = format!("{}\tvmsize\tfilesize", source.as_option());
            let items = parse_from(source, &[&header, row]);
            assert_eq!(items[0].0, "<m::Wrap<T> as core::fmt::Display>::fmt");
        }
    }

    #[test]
    fn legacy_instances_become_one_item() {
        let items = parse(&[
            "symbols\tvmsize\tfilesize",
            "m::show::h3cf32929b81a176f\t10\t10",
            "m::show::hece25661c7fbc733\t20\t20",
        ]);
        assert_eq!(items, [("m::show".to_owned(), 30, 30)]);
    }

    #[test]
    fn other_sources_keep_their_names() {
        let row = "a$LT$b::h0123456789abcdef\t1\t1";
        for source in [
            InfoSource::CompileUnits,
            InfoSource::Inlines,
            InfoSource::RawSymbols,
        ] {
            let header = format!("{}\tvmsize\tfilesize", source.as_option());
            let items = parse_from(source, &[&header, row]);
            assert_eq!(items[0].0, "a$LT$b::h0123456789abcdef");
        }
    }

    #[test]
    fn missing_bloaty_says_how_to_get_it() {
        let err = not_found_or_command(CommandError::Io(std::io::ErrorKind::NotFound.into()));
        assert!(matches!(err, ExtractError::BloatyNotFound));
        assert!(err.to_string().contains("just bloaty"));
    }

    #[test]
    fn other_io_errors_pass_through() {
        let err = not_found_or_command(CommandError::Io(
            std::io::ErrorKind::PermissionDenied.into(),
        ));
        assert!(matches!(err, ExtractError::Command(_)));
    }

    #[test]
    fn bloaty_path_that_isnt_a_file_says_how_to_get_it() {
        let binary = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
        let missing = Path::new("/nonexistent/bloaty");
        let err = Extractor::new(Some(missing), binary, InfoSource::Sections)
            .extract()
            .unwrap_err();
        assert!(matches!(err, ExtractError::BloatyNotFile(_)));
        assert!(err.to_string().contains("just bloaty"));
    }
}
