use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use crate::data::Data;

/// Structured arguments that will be passed to Bloaty.
#[derive(Debug, Clone)]
pub struct Args {
    file: PathBuf,
    config_files: Vec<PathBuf>,
    debug_file: Option<PathBuf>,
    sources: Vec<InfoSource>,
    demangle: Option<Demangle>,
    limit: Option<usize>,
    sort_by: Option<Domain>,
    wide: bool,
    diff_files: Vec<PathBuf>,
    filter: Option<String>,
    pub(crate) mode: Mode,
}

impl Args {
    /// You must always specify a path to a binary to inspect.
    pub fn new(file: PathBuf) -> Self {
        // See https://github.com/google/bloaty/blob/main/doc/using.md for a list of options available.
        Self {
            file,
            config_files: Vec::new(),
            debug_file: None,
            sources: Vec::new(),
            demangle: None,
            limit: None,
            sort_by: None,
            wide: false,
            diff_files: Vec::new(),
            filter: None,
            mode: Mode::Normal,
        }
    }

    /// Convert structured arguments to command-line arguments suitable to pass to Bloaty.
    pub fn as_args(&self) -> Vec<OsString> {
        let Self {
            file,
            config_files,
            debug_file,
            sources,
            demangle,
            limit,
            sort_by,
            wide,
            diff_files,
            filter,
            mode,
        } = self;

        let mut args = Vec::new();
        args.push(file.as_os_str().to_owned());

        if let Some(mode) = mode.as_option() {
            args.push(mode.into());
        }

        for config_file in config_files {
            args.push("-c".into());
            args.push(config_file.as_os_str().to_owned());
        }
        if let Some(demangle) = demangle {
            args.push("--demangle".into());
            args.push(demangle.as_option().into())
        }
        if let Some(debug_file) = debug_file {
            args.push("--debug-file".into());
            args.push(debug_file.as_os_str().to_owned());
        }
        if let Some(limit) = limit {
            args.push("-n".into());
            args.push(limit.to_string().into())
        }
        if let Some(sort_by) = sort_by {
            args.push("-s".into());
            args.push(OsStr::new(sort_by.as_option()).to_owned());
        }
        if *wide {
            args.push("-w".into());
        }
        if !self.sources.is_empty() {
            args.push("-d".into());
            let mut sources = sources.iter().peekable();
            let mut out_sources = OsString::new();
            while let Some(source) = sources.next() {
                out_sources.push(source.as_option());
                if sources.peek().is_some() {
                    out_sources.push(",");
                }
            }
            args.push(out_sources);
        }
        if let Some(filter) = filter {
            args.push("--source-filter".into());
            args.push(OsStr::new(filter).to_owned());
        }

        if !self.diff_files.is_empty() {
            args.push("--".into());
            for diff_file in diff_files {
                args.push(diff_file.as_os_str().to_owned());
            }
        }
        args
    }
}

/// Builder methods.
impl Args {
    fn with_mode(&mut self, mode: Mode) -> &mut Self {
        self.mode = mode;
        self
    }

    /// Output in the TSV format.
    pub fn tsv(&mut self) -> &mut Self {
        self.with_mode(Mode::Tsv)
    }

    /// Output in the CSV format.
    pub fn csv(&mut self) -> &mut Self {
        self.with_mode(Mode::Csv)
    }

    /// Add a config file.
    ///
    /// See [here](https://github.com/google/bloaty/blob/main/doc/using.md#configuration-files)
    /// for more information about config files.
    pub fn with_config_file(&mut self, config_file: PathBuf) -> &mut Self {
        self.config_files.push(config_file);
        self
    }

    /// Specify where to lookup symbol information.
    pub fn with_debug_file(&mut self, debug_file: PathBuf) -> &mut Self {
        self.debug_file = Some(debug_file);
        self
    }

    /// Add a source.
    pub fn with_source(&mut self, source: InfoSource) -> &mut Self {
        self.sources.push(source);
        self
    }

    /// Specify a demangling mode.
    pub fn with_demangle(&mut self, mode: Demangle) -> &mut Self {
        self.demangle = Some(mode);
        self
    }

    /// Specify a number of items to display.
    ///
    /// Bloaty's default is 20 if not specified.
    ///
    /// See [`no_limit`][Self::no_limit].
    pub fn with_limit(&mut self, limit: usize) -> &mut Self {
        self.limit = Some(limit);
        self
    }

    /// Show all items.
    ///
    /// See [`with_limit`][Self::with_limit].
    pub fn no_limit(&mut self) -> &mut Self {
        self.with_limit(0)
    }

    /// What to sort by (largest first).
    ///
    /// [`Domain::Both`] is equivalent to `max(vmsize, filesize)`.
    pub fn with_sort(&mut self, sort_by: Domain) -> &mut Self {
        self.sort_by = Some(sort_by);
        self
    }

    /// Sets the `-w` flag.
    ///
    /// This appears to have no effect.
    pub fn with_wide(&mut self) -> &mut Self {
        self.wide = true;
        self
    }

    /// Add a file to compare against.
    pub fn with_diff_file(&mut self, diff_file: PathBuf) -> &mut Self {
        self.diff_files.push(diff_file);
        self
    }

    /// Filter items by RE2 regular expression.
    pub fn with_filter(&mut self, filter: String) -> &mut Self {
        self.filter = Some(filter);
        self
    }
}

/// The result of running Bloaty on some input.
#[derive(Debug, Clone)]
pub enum Analysis {
    /// Raw data, unparsed.
    Raw(String),
    /// Both raw and parsed data.
    Data {
        /// The output as Bloaty printed it.
        raw: String,
        /// The output parsed into rows.
        data: Data,
    },
    /// Something went wrong in an unexpected manner.
    Error {
        /// What Bloaty wrote to stdout.
        out: String,
        /// What Bloaty wrote to stderr.
        err: String,
    },
}

/// Where to source the information from.
///
/// For more information about what each of these mean, see [here](https://github.com/google/bloaty/blob/main/doc/using.md#data-sources).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(clippy::exhaustive_enums)] // If another source is added, it would be a breaking change anyway
pub enum InfoSource {
    /// See [archive members](https://github.com/google/bloaty/blob/main/doc/using.md#archive-members).
    ArMembers,
    /// See [compile units](https://github.com/google/bloaty/blob/main/doc/using.md#compile-units).
    CompileUnits,
    /// See [inlines](https://github.com/google/bloaty/blob/main/doc/using.md#inlines).
    Inlines,
    /// See [sections](https://github.com/google/bloaty/blob/main/doc/using.md#sections).
    Sections,
    /// See [segments](https://github.com/google/bloaty/blob/main/doc/using.md#segments).
    Segments,
    /// See [symbols](https://github.com/google/bloaty/blob/main/doc/using.md#symbols).
    Symbols,
    /// The same as [`Symbols`][Self::Symbols] with [`Demangle::None`].
    RawSymbols,
    /// The same as [`Symbols`][Self::Symbols] with [`Demangle::Short`].
    ShortSymbols,
    /// The same as [`Symbols`][Self::Symbols] with [`Demangle::Full`].
    FullSymbols,
}

impl InfoSource {
    /// All sources that can be used.
    pub const ALL_SOURCES: [Self; 9] = [
        Self::ArMembers,
        Self::CompileUnits,
        Self::Inlines,
        Self::Sections,
        Self::Segments,
        Self::Symbols,
        Self::RawSymbols,
        Self::ShortSymbols,
        Self::FullSymbols,
    ];

    /// The source as it would be passed to Bloaty on the command line.
    pub fn as_option(self) -> &'static str {
        match self {
            Self::ArMembers => "armembers",
            Self::CompileUnits => "compileunits",
            Self::Inlines => "inlines",
            Self::Sections => "sections",
            Self::Segments => "segments",
            Self::Symbols => "symbols",
            Self::RawSymbols => "rawsymbols",
            Self::ShortSymbols => "shortsymbols",
            Self::FullSymbols => "fullsymbols",
        }
    }
}

/// Controls how Bloaty demangles symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demangle {
    /// No demangling.
    None,
    /// Return types, template parameters and some others are omitted.
    Short,
    /// All information is shown.
    Full,
}

impl Demangle {
    /// The demangling mode as it would be passed to Bloaty on the command line.
    pub fn as_option(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Short => "short",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Normal,
    Csv,
    Tsv,
}

impl Mode {
    fn as_option(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Csv => Some("--csv"),
            Self::Tsv => Some("--tsv"),
        }
    }
}

/// Which domains to report data for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    /// Show both domains.
    Both,
    /// Show the space taken up on disk.
    File,
    /// Show the space taken up in memory once loaded.
    Vm,
}

impl Domain {
    fn as_option(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::File => "file",
            Self::Vm => "vm",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &Args) -> Vec<String> {
        args.as_args()
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect()
    }

    #[test]
    fn bare_args_are_the_binary() {
        assert_eq!(strings(&Args::new("app".into())), ["app"]);
    }

    #[test]
    fn tsv_of_every_row_with_a_debug_file() {
        let mut args = Args::new("app".into());
        args.no_limit()
            .with_source(InfoSource::ShortSymbols)
            .with_debug_file("app.debug".into())
            .tsv();
        assert_eq!(
            strings(&args),
            [
                "app",
                "--tsv",
                "--debug-file",
                "app.debug",
                "-n",
                "0",
                "-d",
                "shortsymbols"
            ]
        );
    }

    #[test]
    fn sources_join_with_commas() {
        let mut args = Args::new("app".into());
        args.with_source(InfoSource::Sections)
            .with_source(InfoSource::Symbols);
        assert_eq!(strings(&args), ["app", "-d", "sections,symbols"]);
    }

    #[test]
    fn every_option_in_order() {
        let mut args = Args::new("app".into());
        args.csv()
            .with_config_file("a.bloaty".into())
            .with_config_file("b.bloaty".into())
            .with_demangle(Demangle::Full)
            .with_debug_file("app.debug".into())
            .with_limit(5)
            .with_sort(Domain::Vm)
            .with_wide()
            .with_source(InfoSource::CompileUnits)
            .with_filter("^std".into())
            .with_diff_file("old".into())
            .with_diff_file("older".into());
        assert_eq!(
            strings(&args),
            [
                "app",
                "--csv",
                "-c",
                "a.bloaty",
                "-c",
                "b.bloaty",
                "--demangle",
                "full",
                "--debug-file",
                "app.debug",
                "-n",
                "5",
                "-s",
                "vm",
                "-w",
                "-d",
                "compileunits",
                "--source-filter",
                "^std",
                "--",
                "old",
                "older"
            ]
        );
    }
}
