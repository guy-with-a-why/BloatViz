use bpaf::{Doc, doc::Style};
use itertools::Itertools;
use strum::IntoEnumIterator;
use tap::Conv;

type StaticDoc = &'static [(&'static str, Style)];

const STAR_STYLE: Style = {
    if cfg!(feature = "dull-color") {
        Style::Metavar
    } else if cfg!(feature = "color") {
        Style::Invalid
    } else {
        Style::Text
    }
};

const BULLET_STR: &str = " * ";

/// Lays out two columns of data, optionally placing an asterisk after some values.
fn variant_columns<F: Fn() -> I, I: IntoIterator<Item = E>, M: Fn(E) -> &'static str, E: Copy>(
    f: F,
    add_star: impl Fn(&E) -> bool,
    map: M,
    spacing: usize,
) -> Vec<(String, Style)> {
    let max_left = f()
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 0)
        .map(|(_, s)| map(s).len())
        .max()
        .expect("must have at least one variant")
        + spacing;
    let (c1, c2) = f()
        .into_iter()
        .enumerate()
        .partition_map::<Vec<_>, Vec<_>, _, _, _>(|(i, e)| {
            let is_star = add_star(&e);
            let s = map(e).to_owned();
            let star = if is_star {
                Some(("*".to_owned(), STAR_STYLE))
            } else {
                None
            };
            let star_offset = if is_star { 1 } else { 0 };
            let padding = " ".repeat(max_left - s.len() - star_offset);
            if i % 2 == 0 {
                itertools::Either::Left([
                    Some((s, Style::Literal)),
                    star,
                    Some((padding, Style::Text)),
                ])
            } else {
                itertools::Either::Right([Some((s, Style::Literal)), star])
            }
        });
    c1.into_iter()
        .zip_longest(c2)
        .flat_map(|row| match row {
            itertools::EitherOrBoth::Both(mut a, mut b) => [
                Some((" | ".to_owned(), Style::Text)),
                a[0].take(),
                a[1].take(),
                a[2].take(),
                b[0].take(),
                b[1].take(),
                Some(("\n\n".to_owned(), Style::Text)),
            ],
            itertools::EitherOrBoth::Left(mut a) => [
                Some((" | ".to_owned(), Style::Text)),
                a[0].take(),
                a[1].take(),
                a[2].take(),
                None,
                None,
                None,
            ],
            itertools::EitherOrBoth::Right(_) => {
                unreachable!("cannot have `n+1` variant without having `n` variants")
            }
        })
        .flatten()
        .collect()
}

fn convert<S: AsRef<str>>(items: Vec<(S, Style)>) -> Doc {
    let items = items
        .iter()
        .map(|(t, s)| (t.as_ref(), *s))
        .collect::<Vec<_>>();
    Doc::from(&*items)
}

/// Utility function to avoid having to put `.to_owned()` on literals when mixing
/// 'static and dynamically-generated help strings.
fn own<'a, II: IntoIterator<Item = (&'a str, Style)>>(
    iter: II,
) -> impl Iterator<Item = (String, Style)> + 'a
where
    II::IntoIter: 'a,
{
    iter.into_iter().map(|(t, s)| (t.to_owned(), s))
}

pub(super) fn usage() -> StaticDoc {
    &[
        ("Usage", Style::Emphasis),
        (": ", Style::Text),
        ("bloatviz", Style::Literal),
        (" [", Style::Text),
        ("OPTIONS", Style::Metavar),
        ("...] ", Style::Text),
        ("BINARY", Style::Metavar),
        (" [", Style::Text),
        ("<OUT FILE>", Style::Metavar),
        ("]", Style::Text),
    ]
}

pub(super) fn out_path_help() -> StaticDoc {
    &[
        ("What to save the output file as\n\n", Style::Text),
        ("Defaults to ", Style::Text),
        ("<BINARY>", Style::Metavar),
        (".svg", Style::Literal),
        (", or ", Style::Text),
        ("out.svg", Style::Literal),
        (
            " if the target's name could not be determined.",
            Style::Text,
        ),
    ]
}

pub(super) fn footer() -> StaticDoc {
    #[cfg(feature = "color")]
    return &[
        (
            "\n\nBy default, the help and version messages will only use color if the output is detected \
            to be a terminal.\n\nThis can be overridden by setting the environment variable ",
            Style::Text,
        ),
        ("FORCE_COLOR", Style::Literal),
        (" to ", Style::Text),
        ("true", Style::Metavar),
        (
            " to force use of color, or by setting the environment variable ",
            Style::Text,
        ),
        ("NO_COLOR", Style::Literal),
        (" to ", Style::Text),
        ("true", Style::Metavar),
        (" to disable color.", Style::Text),
    ];
    #[cfg(not(feature = "color"))]
    return &[];
}

pub(super) fn bloaty_path_help() -> StaticDoc {
    &[
        (
            "Specify a path to the bloaty executable\n\nIf not specified, the command ",
            Style::Text,
        ),
        ("bloaty", Style::Literal),
        (" will be tried.", Style::Text),
    ]
}

pub(super) fn source_help() -> Doc {
    use bloatviz_bloaty::InfoSource;
    let available_sources = variant_columns(
        || InfoSource::ALL_SOURCES,
        |e| {
            matches!(
                e,
                InfoSource::CompileUnits
                    | InfoSource::Inlines
                    | InfoSource::Symbols
                    | InfoSource::ShortSymbols
                    | InfoSource::RawSymbols
                    | InfoSource::FullSymbols
            )
        },
        InfoSource::as_option,
        5,
    );

    let v = std::iter::empty()
        .chain(own([
            ("Set the information source\n\n", Style::Text),
            (
                "For information on what each source means, please check the Bloaty docs at\n\n",
                Style::Text,
            ),
            (
                "https://github.com/google/bloaty/blob/main/doc/using.md#data-sources",
                Style::Literal,
            ),
            (".\n\n \n\n", Style::Text),
            ("Available sources:", Style::Emphasis),
            ("\n\n", Style::Text),
        ]))
        .chain(available_sources)
        .chain(own([
            ("\n\n \n\n", Style::Text),
            ("Note:", Style::Emphasis),
            (" sources marked with a ", Style::Text),
            ("*", STAR_STYLE),
            (" require the use of debug symbols: see ", Style::Text),
            ("--debug-file", Style::Literal),
            (
                "       below on how to use them on a stripped binary.\n\n \n\n",
                Style::Text,
            ),
            ("If no source is specified, the ", Style::Text),
            ("fullsymbols", Style::Literal),
            (" source is used.\n\n \n\n", Style::Text),
            ("symbols", Style::Literal),
            (", ", Style::Text),
            ("shortsymbols", Style::Literal),
            (" and ", Style::Text),
            ("fullsymbols", Style::Literal),
            (
                " read legacy Rust names: the hash goes, the escapes are decoded and instances that only differ by hash become one item.\n\n ",
                Style::Text,
            ),
        ]))
        .collect();
    convert(v)
}

pub(super) fn debug_file_help() -> StaticDoc {
    &[
        ("Where to find symbol information\n\n", Style::Text),
        ("Used for debugging stripped binaries. Pass ", Style::Text),
        ("BINARY", Style::Metavar),
        (
            " as a path to the stripped binary, and specify ",
            Style::Text,
        ),
        ("--debug-file", Style::Literal),
        ("=", Style::Text),
        ("<path to unstripped binary>", Style::Metavar),
        (".\n\n", Style::Text),
        ("This is only needed for certain sources: see ", Style::Text),
        ("Available sources", Style::Emphasis),
        (" above for more information.", Style::Text),
    ]
}

pub(super) fn color_map_help() -> Doc {
    use crate::generate::ColorMap;
    let v = std::iter::empty()
        .chain([
            ("Specify a color mapper\n\n", Style::Text),
            (
                "Color mappers define how nodes get mapped to a position on the color gradient. \
            Different mapping modes highlight different patterns in the data, so are useful under \
            differing circumstances.\n\n \n\n",
                Style::Text,
            ),
            ("Available mappers:", Style::Emphasis),
            ("\n\n", Style::Text),
        ])
        .chain(ColorMap::iter().flat_map(|m| {
            let desc = match m {
                ColorMap::None => "Perform no mapping.",

                ColorMap::Rescale => {
                    "Linearly rescales values such that the lowest value has the \
                    lowest color in\n\n        the gradient, and the highest value has the highest color."
                }

                ColorMap::Uniform => {
                    "Non-linearly remaps colors so that all differences between \
                    consecutive values\n\n        are the same."
                }

                ColorMap::Square => {
                    "Performs a rescale (as above), then squares each value.\n\n        \
                    This has the effect of increasing contrast for high values while decreasing it \
                    \n\n        for low ones."
                }

                ColorMap::Sqrt => {
                    "Performs a rescale (as above), then square roots each value.\n\n        \
                    This has the opposite effect as squaring it."
                }
            };
            std::iter::empty().chain([
                (BULLET_STR, Style::Text),
                (m.conv::<&'static str>(), Style::Literal),
                ("\n\n", Style::Text),
                ("        ", Style::Text),
                (desc, Style::Text),
                ("\n\n \n\n", Style::Text),
            ])
        }))
        .chain([
            ("\n\nIf no mapper is specified, the ", Style::Text),
            ("rescale", Style::Literal),
            (" mapper is used.\n\n ", Style::Text),
        ])
        .collect();
    convert(v)
}

pub(super) fn color_by_help() -> Doc {
    use crate::style::ColorBy;
    let v = std::iter::empty()
        .chain([
            (
                "Change coloring method\n\nThese methods control how a node is assigned a value, \
                before the color mapper (see above) is used.\n\n \n\n",
                Style::Text
            ),
            ("Available methods:", Style::Emphasis),
            ("\n\n", Style::Text),
        ])
        .chain(ColorBy::iter().flat_map(|m| {
            let desc = match m {
                ColorBy::Random => "Nodes are assigned uniform non-repeated random values from a set seed.",
                ColorBy::Depth => "How deep in the tree a node is (the number of parent namespaces).",
                ColorBy::Characters => "The number of characters in the node's name.",
                ColorBy::SpecialCharacters => {
                    "The number of special characters in the node's name.\n\n        \
                    ASCII punctuation, ASCII digits and all control characters are considered\n\n        \
                    \"special\" characters."
                },
                ColorBy::Vmsize => "The total VM size of the node and all its children.",
                ColorBy::Filesize => "The total filesize of the node and all its children.",
                ColorBy::Totalsize => "The total (VM + file) size of the node and all its children.",
                ColorBy::Age => {
                    "When git last changed the source lines behind the node's bytes.\n\n        \
                    Needs `-d inlines` and a checkout (see `--repo`). Grey nodes have no tracked\n\n        \
                    lines. Without `--theme`, uses viridis: dark is old, yellow is new."
                },
            };
            std::iter::empty()
                .chain([
                    (BULLET_STR, Style::Text),
                    (m.conv::<&'static str>(), Style::Literal),
                    ("\n\n", Style::Text),
                    ("        ", Style::Text),
                    (desc, Style::Text),
                    ("\n\n \n\n", Style::Text)
                ])
        }))
        .chain([
            ("\n\nIf no method is specified, the ", Style::Text),
            ("random", Style::Literal),
            (" method is used.\n\n ", Style::Text),
        ])
        .collect();
    convert(v)
}

pub(super) fn theme_help() -> Doc {
    let available_themes = variant_columns(
        crate::style::ColorTheme::all_variants,
        |_| false,
        |e| e.name(),
        5,
    );

    let v = std::iter::empty()
        .chain(own([
            (
                "Set the color theme of the generated SVG\n\n \n\n",
                Style::Text,
            ),
            ("Available themes:", Style::Emphasis),
            ("\n\n", Style::Text),
        ]))
        .chain(available_themes)
        .chain(own([
            ("\n\n", Style::Text),
            ("Note:", Style::Emphasis),
            (" each theme name can be suffixed with ", Style::Text),
            ("-reversed", Style::Literal),
            (" or ", Style::Text),
            ("-rev", Style::Literal),
            (
                " to invert the       gradient.\n\n \n\nIf no theme is specified, the ",
                Style::Text,
            ),
            ("huebow", Style::Literal),
            (" theme is used.\n\n ", Style::Text),
        ]))
        .collect();
    convert(v)
}

pub(super) fn size_by_help() -> Doc {
    use crate::style::SizeBy;
    let v = std::iter::empty()
        .chain([
            ("Change how nodes are sized\n\n \n\n", Style::Text),
            ("Available methods:", Style::Emphasis),
            ("\n\n", Style::Text),
        ])
        .chain(SizeBy::iter().flat_map(|m| {
            let desc = match m {
                SizeBy::Vmsize => "Total VM size of the node and its children",
                SizeBy::Filesize => "Total filesize of the node and its children",
                SizeBy::Totalsize => "Total (VM + file) size of the node and its children",
            };
            std::iter::empty().chain([
                (BULLET_STR, Style::Text),
                (m.conv::<&'static str>(), Style::Literal),
                ("\n\n", Style::Text),
                ("        ", Style::Text),
                (desc, Style::Text),
                ("\n\n \n\n", Style::Text),
            ])
        }))
        .chain([
            ("\n\nNote:", Style::Emphasis),
            (" The \"size\" suffix can be omitted.\n\n \n\n", Style::Text),
            ("If no method is specified, the ", Style::Text),
            ("totalsize", Style::Literal),
            (" method is used.\n\n ", Style::Text),
        ])
        .collect();
    convert(v)
}

pub(super) fn split_on_help() -> StaticDoc {
    &[
        (
            "What to treat as a separator between namespaces\n\nThis option can be repeated, \
            where namespace splits are done in argument order - thus ",
            Style::Text,
        ),
        ("<", Style::Text),
        ("-n", Style::Literal),
        ("=", Style::Literal),
        (":", Style::Metavar),
        (" ", Style::Text),
        ("-n", Style::Literal),
        ("=", Style::Literal),
        ("::", Style::Metavar),
        (">", Style::Text),
        (" has different semantics to ", Style::Text),
        ("<", Style::Text),
        ("-n", Style::Literal),
        ("=", Style::Literal),
        ("::", Style::Metavar),
        (" ", Style::Text),
        ("-n", Style::Literal),
        ("=", Style::Literal),
        (":", Style::Metavar),
        (">", Style::Text),
        (
            "; the former will create empty namespaces from consecutive colons in the first pass \
            and not split anything in the second path, while the latter will not create those empty \
            namespaces.\n\nA separator inside ",
            Style::Text,
        ),
        ("<…>", Style::Literal),
        (
            " or right before generic arguments doesn't split, so ",
            Style::Text,
        ),
        ("<Vec::<u8> as Debug>::fmt", Style::Literal),
        (" splits on ", Style::Text),
        ("::", Style::Metavar),
        (" into ", Style::Text),
        ("<Vec::<u8> as Debug>", Style::Literal),
        (" and ", Style::Text),
        ("fmt", Style::Literal),
        (
            ". A name whose brackets don't balance, such as ",
            Style::Text,
        ),
        ("operator<", Style::Literal),
        (
            ", splits on every separator.\n\n \n\nBest choices for this option will depend on the ",
            Style::Text,
        ),
        ("language", Style::Emphasis),
        (" used to create the target and the choice of ", Style::Text),
        ("--source", Style::Literal),
        (":\n\n", Style::Text),
        (BULLET_STR, Style::Text),
        ("C", Style::Emphasis),
        (" ", Style::Text),
        ("symbols", Style::Literal),
        (": Project specific, but ", Style::Text),
        ("_", Style::Metavar),
        (" is frequently used.\n\n", Style::Text),
        (BULLET_STR, Style::Text),
        ("C++", Style::Emphasis),
        ("/", Style::Text),
        ("Rust", Style::Emphasis),
        (" ", Style::Text),
        ("symbols", Style::Literal),
        (": Typically ", Style::Text),
        ("::", Style::Metavar),
        (".\n\n", Style::Text),
        (BULLET_STR, Style::Text),
        ("Rust", Style::Emphasis),
        (" ", Style::Text),
        ("compileunits", Style::Literal),
        (": ", Style::Text),
        ("/", Style::Metavar),
        (".\n\n \n\n", Style::Text),
        ("Note:", Style::Emphasis),
        (
            " If no value is given for this option, symbol names will not be namespaced.       This \
            will likely lead to an unreadable flat structure, as well as taking       significantly \
            longer during layout.\n\n ",
            Style::Text,
        ),
    ]
}

pub(super) fn namespace_help() -> StaticDoc {
    &[
        ("Include only listed namespaces\n\nBoth ", Style::Text),
        ("--namespace", Style::Literal),
        (" and ", Style::Text),
        ("--exclude", Style::Literal),
        (
            " can be specified multiple times.\n\nA value is split on ",
            Style::Text,
        ),
        ("--split-on", Style::Literal),
        (
            " and matches the names that begin with those whole segments. A value ending in ",
            Style::Text,
        ),
        ("*", Style::Literal),
        (
            " matches the names that start with the text before it.\n\nIf ",
            Style::Text,
        ),
        ("--namespace", Style::Literal),
        (
            " is specified at least once, then only explicitly included namespaces will be searched. \
            Otherwise, all namespaces will be searched.\n\n \n\nExclusions take priority over inclusions: \
            any namespace that has been explicitly excluded will not show up in the output, regardless \
            of whether it (or any parent/child namespaces) have been explicitly included.",
            Style::Text,
        ),
        ("\n\n ", Style::Text),
    ]
}

pub(super) fn exclude_help() -> StaticDoc {
    &[
        ("Ignore specific namespaces\n\nSee ", Style::Text),
        ("--namespace", Style::Literal),
        (" for full semantics.", Style::Text),
    ]
}
