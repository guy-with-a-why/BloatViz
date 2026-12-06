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

/// Data parsed from Bloaty's output.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(tsv: &str) -> Result<Data, DataError> {
        Data::parse(tsv.lines().map(|l| l.split('\t').collect()))
    }

    #[test]
    fn rows_carry_names_and_sizes() {
        let data =
            parse("symbols\tvmsize\tfilesize\nmain\t10\t20\n[section .bss]\t64\t0\n").unwrap();
        let rows = data.iter().collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get(InfoSource::Symbols), Some("main"));
        assert_eq!(rows[0].size(), SizeInfo { file: 20, vm: 10 });
        assert_eq!(rows[1].get(InfoSource::Symbols), Some("[section .bss]"));
        assert_eq!(rows[1].size(), SizeInfo { file: 0, vm: 64 });
    }

    #[test]
    fn columns_follow_the_header_order() {
        let data = parse("filesize\tsections\tsymbols\tvmsize\n20\t.text\tmain\t10\n").unwrap();
        let row = data.iter().next().unwrap();
        assert_eq!(row.get(InfoSource::Sections), Some(".text"));
        assert_eq!(row.get(InfoSource::Symbols), Some("main"));
        assert_eq!(row.get(InfoSource::CompileUnits), None);
        assert_eq!(row.size(), SizeInfo { file: 20, vm: 10 });
    }

    #[test]
    fn header_alone_gives_no_rows() {
        let data = parse("symbols\tvmsize\tfilesize\n").unwrap();
        assert_eq!(data.iter().count(), 0);
    }

    #[test]
    fn empty_output_has_no_header() {
        assert!(matches!(parse(""), Err(DataError::NoHeader)));
    }

    #[test]
    fn unknown_header_is_named() {
        let err = parse("symbols\tbogus\tfilesize\n").unwrap_err();
        assert!(matches!(err, DataError::UnknownHeader(ref h) if h == "bogus"));
    }

    #[test]
    fn short_row_is_rejected() {
        let err = parse("symbols\tvmsize\tfilesize\nmain\t10\n").unwrap_err();
        assert!(matches!(err, DataError::MismatchedLength(3, 2)));
    }

    #[test]
    fn negative_size_is_rejected() {
        let err = parse("symbols\tvmsize\tfilesize\nmain\t-1\t20\n").unwrap_err();
        assert!(matches!(err, DataError::InvalidSize(ref s, _) if s == "-1"));
    }

    #[test]
    fn row_needs_both_sizes() {
        let err = parse("symbols\tvmsize\nmain\t10\n").unwrap_err();
        assert!(matches!(err, DataError::NoSize));
    }
}
