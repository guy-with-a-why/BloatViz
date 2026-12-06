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
    extract::ExtractError,
    generate::{Colorizer, TreeError},
};

mod arg_help;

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

    construct! {
        StyleArgs {
            theme_info,
            map_colors,
            color_by,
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

        let theme = self
            .style_args
            .theme_info
            .map_or(crate::style::ColorTheme::DEFAULT, |t| t.0);
        let reversed = self.style_args.theme_info.is_some_and(|t| t.1);
        let color = Colorizer::new(theme, self.style_args.map_colors, self.style_args.color_by)
            .reverse(reversed);

        crate::generate::Generator::new(
            items,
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
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn check_parser_invariants() {
        args().check_invariants(false)
    }

    const REFERENCE: &str = include_str!("../doc/arg-reference.md");

    fn words(text: &str) -> BTreeSet<&str> {
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|word| !word.is_empty())
            .collect()
    }

    /// The flags in `heads`: `--` and a lowercase letter, or `-` and one letter.
    fn flags<'a>(heads: impl Iterator<Item = &'a str>) -> BTreeSet<&'a str> {
        heads
            .flat_map(words)
            .filter(|word| {
                matches!(word.as_bytes(), [b'-', b'-', c, ..] if c.is_ascii_lowercase())
                    || matches!(word.as_bytes(), [b'-', c] if c.is_ascii_alphabetic())
            })
            .collect()
    }

    /// Fails with what the code has that the reference lacks, and the reverse.
    #[track_caller]
    fn assert_same(what: &str, code: &BTreeSet<&str>, reference: &BTreeSet<&str>) {
        let missing: Vec<_> = code.difference(reference).collect();
        let extra: Vec<_> = reference.difference(code).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{what} in arg-reference.md: missing {missing:?}, extra {extra:?}"
        );
    }

    #[test]
    fn reference_lists_the_flags_in_the_help() {
        let help = args()
            .run_inner(["--help", "--help"].as_slice())
            .unwrap_err()
            .unwrap_stdout();
        let help = flags(help.lines().filter_map(|line| {
            let option = line.trim_start();
            (line.len() - option.len() <= 8 && option.starts_with('-'))
                .then(|| option.split("  ").next().unwrap_or(option))
        }));
        let reference = flags(
            REFERENCE
                .lines()
                .filter(|line| line.starts_with("* `-"))
                .map(|line| line.split('—').next().unwrap_or(line)),
        );
        assert_same("flags", &help, &reference);
    }

    /// The reference's lines for `flag`: its own and the ones under it, up to the next option or heading.
    #[track_caller]
    fn section(flag: &str) -> Vec<&'static str> {
        let marker = format!("`--{flag}=");
        let mut lines = REFERENCE
            .lines()
            .skip_while(|line| !(line.starts_with("* ") && line.contains(&marker)));
        let first = lines
            .next()
            .unwrap_or_else(|| panic!("arg-reference.md has no `--{flag}=` bullet"));
        std::iter::once(first)
            .chain(lines.take_while(|line| !line.starts_with("* ") && !line.starts_with('#')))
            .collect()
    }

    /// The `value` of each ``  * `value` `` bullet, and the one marked as the default.
    fn bullets<'a>(section: &[&'a str]) -> (BTreeSet<&'a str>, Vec<&'a str>) {
        let mut values = BTreeSet::new();
        let mut defaults = Vec::new();
        for line in section {
            if let Some(value) = line
                .strip_prefix("  * `")
                .and_then(|rest| rest.split('`').next())
                .filter(|value| !value.is_empty())
            {
                values.insert(value);
                if line.contains("**Default**") {
                    defaults.push(value);
                }
            }
        }
        (values, defaults)
    }

    #[track_caller]
    fn check_values(flag: &str, values: &[&str], default: &str) {
        let (listed, defaults) = bullets(&section(flag));
        let expected: BTreeSet<_> = values.iter().copied().collect();
        assert_same(&format!("--{flag} values"), &expected, &listed);
        assert_eq!(defaults, [default], "--{flag} default in arg-reference.md");
    }

    #[test]
    fn reference_lists_the_values_and_default_of_each_option() {
        use strum::VariantNames;

        let Args {
            bloaty_args,
            namespace_args,
            style_args,
            ..
        } = args()
            .run_inner(["BINARY"].as_slice())
            .expect("the defaults parse");

        check_values(
            "source",
            &bloatviz_bloaty::InfoSource::ALL_SOURCES.map(bloatviz_bloaty::InfoSource::as_option),
            bloaty_args.source.as_option(),
        );
        check_values(
            "map-colors",
            crate::generate::ColorMap::VARIANTS,
            style_args.map_colors.into(),
        );
        check_values(
            "color-by",
            crate::style::ColorBy::VARIANTS,
            style_args.color_by.into(),
        );
        check_values(
            "size-by",
            crate::style::SizeBy::VARIANTS,
            namespace_args.size_by.into(),
        );

        let section = section("theme");
        let (_, defaults) = bullets(&section);
        assert_eq!(
            defaults,
            [crate::style::ColorTheme::DEFAULT.name()],
            "--theme default in arg-reference.md"
        );
        let listed: BTreeSet<_> = section
            .iter()
            .skip_while(|line| !line.ends_with("```txt"))
            .skip(1)
            .take_while(|line| !line.trim_start().starts_with("```"))
            .flat_map(|line| line.split_whitespace())
            .collect();
        let themes = crate::style::ColorTheme::all_variants();
        let expected: BTreeSet<_> = themes.iter().map(crate::style::ColorTheme::name).collect();
        assert_same("--theme values", &expected, &listed);
    }
}
