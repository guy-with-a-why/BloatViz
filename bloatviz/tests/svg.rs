//! Snapshot of the SVG drawn for a small, fixed bloaty output.

use std::path::Path;

use bloatviz::{
    extract::Extractor,
    generate::{ColorMap, Colorizer, Generator},
    style::{ColorBy, ColorTheme, SizeBy},
};
use bloatviz_bloaty::{InfoSource, data::Data};

/// Replaces the body of the one `tag` element with the name of the file it embeds.
fn blank(svg: &str, tag: &str, file: &str) -> String {
    let start = svg.find(&format!("<{tag}")).unwrap();
    let body = start + svg[start..].find('>').unwrap() + 1;
    let end = svg.find(&format!("</{tag}>")).unwrap();
    format!("{}\n[{file}]\n{}", &svg[..body], &svg[end..])
}

#[test]
fn small_tsv() {
    let tsv = include_str!("fixtures/small.tsv");
    let data = Data::parse(tsv.lines().map(|l| l.split('\t').collect())).unwrap();
    let items = Extractor::new(None, Path::new("small"), InfoSource::Symbols)
        .parse(&data)
        .unwrap();
    let split = vec!["::".to_owned()];
    let color = Colorizer::new(ColorTheme::Huebow, ColorMap::Rescale, ColorBy::Random);
    let mut generator =
        Generator::new(&items, vec![], vec![], &split, color, SizeBy::Totalsize).unwrap();
    generator.set_name("Symbols: small");
    let svg = generator.generate_string();
    let svg = blank(&svg, "style", "include/style.css");
    let svg = blank(&svg, "script", "include/script.js");
    insta::assert_snapshot!(svg);
}
