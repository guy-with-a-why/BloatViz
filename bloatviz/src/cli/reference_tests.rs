use std::collections::BTreeSet;

use super::*;

const REFERENCE: &str = include_str!("../../doc/arg-reference.md");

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
