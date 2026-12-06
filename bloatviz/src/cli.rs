//! Handles command-line arguments and connecting extraction to generation.
//!
//! See [`Args::parse`] and [`Args::run`].
//!
//! For an in-depth explanation of what each argument does, run the executable with `--help --help`.
#![doc = include_str!("../doc/arg-reference.md")]
use std::path::PathBuf;

use bpaf::{Bpaf, Parser};
use heck::{ToKebabCase, ToTitleCase};
use suggest::Suggest;
use tap::Tap;
use thiserror::Error;

use crate::{
    blame::{Blame, BlameError},
    extract::ExtractError,
    generate::{Colorizer, TreeError},
};

mod arg_help;
#[cfg(test)]
mod reference_tests;

/// Command Line Arguments for bloatviz
#[derive(Debug, Clone)]
pub struct Args {
    bloaty_args: BloatyArgs,
    style_args: StyleArgs,
    namespace_args: NamespaceArgs,
    binary: PathBuf,
    out_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct BloatyArgs {
    bloaty_path: Option<PathBuf>,
    source: bloatviz_bloaty::InfoSource,
    dump: Option<PathBuf>,
    debug_file: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct StyleArgs {
    theme_info: Option<(crate::style::ColorTheme, bool)>,
    map_colors: crate::generate::ColorMap,
    color_by: crate::style::ColorBy,
    repo: Option<PathBuf>,
    include_name: IncludeName,
}

#[derive(Debug, Clone)]
struct NamespaceArgs {
    size_by: crate::style::SizeBy,
    split_on: Vec<String>,
    max_depth: Option<usize>,
    namespace: Vec<String>,
    exclude: Vec<String>,
}

/// Options for diagram title
#[derive(Debug, Clone, Bpaf)]
#[bpaf(fallback(IncludeName::Auto), private)]
pub enum IncludeName {
    /// Do not include a name
    #[bpaf(long("no-name"))]
    No,
    /// Include a name based on the target binary
    #[bpaf(long("auto-name"))]
    Auto,
    /// Explicitly set the name
    Override {
        /// The name to show.
        #[bpaf(long("name"), argument("NAME"), help("Explicitly set the name"))]
        name: String,
    },
}

fn args() -> bpaf::OptionParser<Args> {
    use bpaf::{construct, positional, short};

    let bloaty_args = bloaty_args().group_help("Bloaty options:");
    let style_args = style_args().group_help("Style options:");
    let namespace_args = namespace_args().group_help("Namespace options:");

    construct! {
        Args {
            bloaty_args,
            style_args,
            namespace_args,
            binary(positional("BINARY").help("The binary to inspect")),
            out_path(positional("OUT FILE").help(arg_help::out_path_help()).optional())
        }
    }
    .to_options()
    .fallback_to_usage()
    .help_parser(
        short('h')
            .long("help")
            .help("Prints help information; pass twice for full descriptions"),
    )
    .usage(arg_help::usage())
    .header("Generate a visualization of the relative sizes of symbols in a binary file.")
    .footer(arg_help::footer())
}

fn bloaty_args() -> impl Parser<BloatyArgs> {
    use bloatviz_bloaty::InfoSource;
    use bpaf::{construct, long, short};

    let bloaty_path = short('b')
        .long("bloaty-path")
        .help(arg_help::bloaty_path_help())
        .env("BLOATY_PATH")
        .argument("PATH")
        .optional();

    let source = short('d')
        .long("source")
        .help(arg_help::source_help())
        .argument::<String>("SOURCE")
        .parse(|from| {
            for s in InfoSource::ALL_SOURCES {
                let name = s.as_option();
                if name == from {
                    return Ok(s);
                }
            }
            if let Some(sugg) = InfoSource::ALL_SOURCES
                .map(InfoSource::as_option)
                .suggest(&from)
            {
                Err(format!("did you mean '{sugg}'?"))
            } else {
                Err("unknown source".to_owned())
            }
        })
        .fallback(InfoSource::FullSymbols);

    let dump = long("dump")
        .help("Dump Bloaty's raw output to a file")
        .argument("FILE")
        .optional();

    let debug_file = short('f')
        .long("debug-file")
        .help(arg_help::debug_file_help())
        .argument("FILE")
        .optional();

    construct! {
        BloatyArgs {
            bloaty_path,
            source,
            dump,
            debug_file
        }
    }
}

fn style_args() -> impl Parser<StyleArgs> {
    use bpaf::{construct, long, short};

    use crate::{generate::ColorMap, style::ColorBy};

    let theme_info = theme().optional();
    let map_colors = long("map-colors")
        .help(arg_help::color_map_help())
        .argument("MAP")
        .parse(ColorMap::parse)
        .fallback(ColorMap::Rescale);
    let color_by = short('c')
        .long("color-by")
        .help(arg_help::color_by_help())
        .argument("METHOD")
        .fallback(ColorBy::Random);
    let repo = long("repo")
        .help("The git checkout the binary was built from, for `--color-by age`")
        .argument("DIR")
        .optional();

    construct! {
        StyleArgs {
            theme_info,
            map_colors,
            color_by,
            repo,
            include_name()
        }
    }
}

fn theme() -> impl Parser<(crate::style::ColorTheme, bool)> {
    bpaf::long("theme")
        .short('t')
        .help(arg_help::theme_help())
        .argument::<String>("THEME")
        .parse(|s| {
            let s = s.to_kebab_case();
            let (s, rev) = match s
                .strip_suffix("-reversed")
                .or_else(|| s.strip_suffix("-rev"))
            {
                Some(s) => (s, true),
                None => (&*s, false),
            };
            let theme = crate::style::ColorTheme::all_variants()
                .into_iter()
                .find(|theme| theme.name() == s);
            if let Some(theme) = theme {
                Ok((theme, rev))
            } else {
                let mut variants = crate::style::ColorTheme::all_variants()
                    .into_iter()
                    .map(|s| s.name().to_kebab_case())
                    .collect::<Vec<_>>();
                variants.extend(
                    variants
                        .iter()
                        .flat_map(|v| [format!("{v}-rev"), format!("{v}-reversed")])
                        .collect::<Vec<_>>(),
                );
                if let Some(suggestion) = variants.suggest(s) {
                    Err(format!("did you mean '{suggestion}'?"))
                } else {
                    Err("unknown theme".to_string())
                }
            }
        })
}

fn namespace_args() -> impl Parser<NamespaceArgs> {
    use bpaf::{construct, short};

    let size_by = short('s')
        .long("size-by")
        .help(arg_help::size_by_help())
        .argument("SORT")
        .fallback(crate::style::SizeBy::Totalsize);
    let split_on = short('n')
        .long("split-on")
        .help(arg_help::split_on_help())
        .argument("SEP")
        .many();
    let max_depth = short('m')
        .long("max-depth")
        .help("Ignore symbols deeper than this")
        .argument("NUM")
        .optional();
    let namespace = short('N')
        .long("namespace")
        .help(arg_help::namespace_help())
        .argument("NS")
        .many();
    let exclude = short('X')
        .long("exclude")
        .help(arg_help::exclude_help())
        .argument("NS")
        .many();

    construct! {
        NamespaceArgs {
            size_by,
            split_on,
            max_depth,
            namespace,
            exclude,
        }
    }
}

impl Args {
    /// Parses the command-line arguments as defined in [`mod@std::env`].
    ///
    /// This is intended for use by the main binary only.
    #[must_use = "extraction and generation only occurs when `run()` is called"]
    pub fn parse() -> Self {
        args().run()
    }

    /// Parses given arguments for use in tests and other libraries.
    #[must_use]
    pub fn parse_from(from: &[&str]) -> Self {
        match args().run_inner(from) {
            Ok(t) => t,
            Err(err) => std::process::exit(err.exit_code()),
        }
    }

    /// Performs extraction and generation as specified by the arguments.
    ///
    /// For more detail on the steps involved, see [extraction][crate::extract] and [generation][crate::generate].
    pub fn run(self) -> Result<(), CliError> {
        if !self.binary.is_file() {
            return Err(CliError::TargetNotFile);
        }
        let by_age = self.style_args.color_by == crate::style::ColorBy::Age;
        if by_age && self.bloaty_args.source != bloatviz_bloaty::InfoSource::Inlines {
            return Err(CliError::AgeNeedsInlines);
        }
        if !by_age && self.style_args.repo.is_some() {
            return Err(CliError::RepoNeedsAge);
        }
        let extractor = crate::extract::Extractor::new(
            self.bloaty_args.bloaty_path.as_deref(),
            &self.binary,
            self.bloaty_args.source,
        )
        .tap_mut(|e| {
            if let Some(ref debug_file) = self.bloaty_args.debug_file {
                e.set_debug_file(debug_file);
            }
        });

        let data = match extractor.extract()? {
            bloatviz_bloaty::Analysis::Raw(_) => unreachable!("the 'tsv' format has been selected"),
            bloatviz_bloaty::Analysis::Data { raw, data } => {
                if let Some(dump) = self.bloaty_args.dump {
                    std::fs::write(dump, raw).map_err(CliError::DumpFailed)?;
                }
                data
            }
            bloatviz_bloaty::Analysis::Error { out, err } => {
                return Err(CliError::GenericFailure {
                    stdout: out,
                    stderr: err,
                });
            }
        };

        let items = extractor.parse(&data)?;

        let blame = if by_age {
            let repo = self.style_args.repo.unwrap_or_else(|| PathBuf::from("."));
            let blame = Blame::load(&repo, items.iter().map(|i| &*i.name))?;
            if blame.is_empty() {
                return Err(CliError::NothingBlamed(repo));
            }
            Some(blame)
        } else {
            None
        };

        let out_path = self.out_path.unwrap_or_else(|| {
            let name = crate::util::bare_name(&self.binary).unwrap_or("bv-out");
            format!("{name}.svg").into()
        });

        let name = match self.style_args.include_name {
            IncludeName::No => None,
            IncludeName::Auto => self
                .binary
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .map(|n| {
                    format!(
                        "{}: {n}",
                        self.bloaty_args.source.as_option().to_title_case()
                    )
                }),
            IncludeName::Override { name } => Some(name),
        };

        let default_theme = if by_age {
            crate::style::ColorTheme::Colorous(crate::style::ColorousGradient::Viridis)
        } else {
            crate::style::ColorTheme::DEFAULT
        };
        let theme = self.style_args.theme_info.map_or(default_theme, |t| t.0);
        let reversed = self.style_args.theme_info.is_some_and(|t| t.1);
        let color = Colorizer::new(theme, self.style_args.map_colors, self.style_args.color_by)
            .reverse(reversed);

        crate::generate::Generator::new(
            &items,
            self.namespace_args.namespace,
            self.namespace_args.exclude,
            &self.namespace_args.split_on,
            color,
            self.namespace_args.size_by,
        )?
        .tap_mut(|g| {
            if let Some(ref name) = name {
                g.set_name(name);
            }
        })
        .tap_mut(|g| {
            if let Some(ref blame) = blame {
                g.set_blame(blame);
            }
        })
        .tap_mut(|g| g.set_max_depth(self.namespace_args.max_depth))
        .write_to_path(&out_path)
        .map_err(CliError::SaveError)
    }
}

/// An error encountered during execution of the program.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CliError {
    /// Specified target binary was not a file.
    #[error("specified target was not a file")]
    TargetNotFile,
    /// An error was encountered during extraction.
    #[error("error during extraction: {}", .0)]
    ExtractError(
        #[from]
        #[source]
        ExtractError,
    ),
    /// The namespace tree couldn't be built.
    #[error(transparent)]
    TreeError(#[from] TreeError),
    /// Could not save the raw Bloaty output (when the `--dump` argument is specified).
    #[error("could not save bloaty output: {}", .0)]
    DumpFailed(#[source] std::io::Error),
    /// Failed to save output.
    #[error("could not save SVG: {}", .0)]
    SaveError(#[source] std::io::Error),
    /// `--color-by age` was given without `-d inlines`.
    #[error("`--color-by age` needs `-d inlines`")]
    AgeNeedsInlines,
    /// `--repo` was given without `--color-by age`.
    #[error("`--repo` only applies to `--color-by age`")]
    RepoNeedsAge,
    /// `git blame` couldn't be run.
    #[error(transparent)]
    BlameError(#[from] BlameError),
    /// No `path:line` from Bloaty matched a file tracked in the checkout.
    #[error(
        "no source line matched a tracked file under '{}'\nhelp: pass the checkout the binary was built from with --repo, and build it with debug info",
        .0.display()
    )]
    NothingBlamed(PathBuf),
    /// Bloaty failed, and we don't know why.
    #[error("bloaty failed in an unknown way")]
    GenericFailure {
        /// What Bloaty wrote to stdout.
        stdout: String,
        /// What Bloaty wrote to stderr.
        stderr: String,
    },
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn check_parser_invariants() {
        args().check_invariants(false)
    }

    #[test]
    fn age_needs_the_inlines_source() {
        let binary = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let err = Args::parse_from(&["-c", "age", binary]).run().unwrap_err();
        assert!(matches!(err, CliError::AgeNeedsInlines));
    }

    #[test]
    fn repo_needs_age() {
        let binary = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let err = Args::parse_from(&["--repo", ".", binary])
            .run()
            .unwrap_err();
        assert!(matches!(err, CliError::RepoNeedsAge));
    }
}
