//! Parse bloaty output for analysis

use std::collections::HashMap;

use thiserror::Error;

use crate::InfoSource;

/// Errors that can occur when trying to parse Bloaty's output.
#[derive(Debug, Clone, Error)]
pub enum DataError {
    /// No header line (CSV/TSV formats).
    #[error("no header line present")]
    NoHeader,
    /// The header line contained an unknown key.
    #[error("unknown header '{}'", .0)]
    UnknownHeader(String),
    /// A data row did not contain the same number of items as the header.
    #[error("mismatched line length: expected {} items, found {}", .0, .1)]
    MismatchedLength(usize, usize),
    /// A [vm/file]size was invalid.
    #[error("could not parse size '{}': {}", .0, .1)]
    InvalidSize(String, #[source] std::num::ParseIntError),
    /// A data row did not have any size information.
    #[error("row did not have any size information")]
    NoSize,
}

/// Data prsed from Bloaty's output.
///
/// You likely want to use the [`iter(..)`][Self::iter] method to iterate over the rows.
#[derive(Debug, Clone)]
pub struct Data {
    rows: Vec<Row>,
}

impl<'a> IntoIterator for &'a Data {
    type Item = &'a Row;

    type IntoIter = std::slice::Iter<'a, Row>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

/// Information on a single item in the target.
#[derive(Debug, Clone)]
pub struct Row {
    items: HashMap<InfoSource, String>,
    size: SizeInfo,
}

impl Row {
    /// Get the information about the item's size, in whichever domains
    /// were requested.
    pub fn size(&self) -> SizeInfo {
        self.size
    }

    /// Get the name of the item from a specified source.
    pub fn get(&self, source: InfoSource) -> Option<&str> {
        self.items.get(&source).map(|s| &**s)
    }
}

/// An item's size in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeInfo {
    /// Bytes the item takes up in the file.
    pub file: usize,
    /// Bytes the item takes up in memory once loaded.
    pub vm: usize,
}

impl Data {
    /// Returns an iterator over the rows.
    pub fn iter(&self) -> std::slice::Iter<'_, Row> {
        self.rows.iter()
    }

    /// Parses Bloaty's output.
    ///
    /// `all_items` should include the header line, and each line should be split into its components.
    pub fn parse<'a>(all_items: impl IntoIterator<Item = Vec<&'a str>>) -> Result<Self, DataError> {
        let mut iter = all_items.into_iter();
        let header = iter.next().ok_or(DataError::NoHeader)?;
        let header = header
            .into_iter()
            .map(|h| {
                let as_source = InfoSource::ALL_SOURCES
                    .iter()
                    .copied()
                    .find(|s| s.as_option() == h);
                if h == "vmsize" {
                    Ok(HeaderItem::Vmsize)
                } else if h == "filesize" {
                    Ok(HeaderItem::Filesize)
                } else if let Some(source) = as_source {
                    Ok(HeaderItem::Source(source))
                } else {
                    Err(DataError::UnknownHeader(h.to_owned()))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;

        let rows = iter
            .map(|row| {
                if row.len() != header.len() {
                    return Err(DataError::MismatchedLength(header.len(), row.len()));
                }

                let mut size = SizeBuilder::default();
                let items = header
                    .iter()
                    .zip(row)
                    .map(|(&key, data)| {
                        // Store closure in a variable to prevent compiling two identical closure types
                        let could_not_parse = |e| DataError::InvalidSize(data.to_owned(), e);
                        match key {
                            HeaderItem::Source(s) => Ok(Some((s, data.to_owned()))),
                            HeaderItem::Filesize => {
                                size.add_file(data.parse().map_err(could_not_parse)?);
                                Ok(None)
                            }
                            HeaderItem::Vmsize => {
                                size.add_vm(data.parse().map_err(could_not_parse)?);
                                Ok(None)
                            }
                        }
                    })
                    // Skips `Ok(None)` values - only passes through `Ok((key, name))` and `Err(e)` values
                    .filter_map(Result::transpose)
                    .collect::<Result<HashMap<_, _>, _>>()?;

                Ok(Row {
                    items,
                    size: size.build().ok_or(DataError::NoSize)?,
                })
            })
            .collect::<Result<_, _>>()?;

        Ok(Self { rows })
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct SizeBuilder {
    file: Option<usize>,
    vm: Option<usize>,
}

impl SizeBuilder {
    fn add_file(&mut self, file: usize) {
        self.file = Some(file);
    }

    fn add_vm(&mut self, vm: usize) {
        self.vm = Some(vm);
    }

    fn build(self) -> Option<SizeInfo> {
        match (self.file, self.vm) {
            (Some(file), Some(vm)) => Some(SizeInfo { file, vm }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderItem {
    Source(InfoSource),
    Filesize,
    Vmsize,
}
