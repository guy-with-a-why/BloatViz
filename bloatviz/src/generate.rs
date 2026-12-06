//! Generate an (interactive) SVG from symbols.
//!
//! See [`Generator::new(..)`][Generator::new] and [`Generator::write_to_path(..)`][Generator::write_to_path].

use std::{borrow::Cow, path::Path};

use svg::node::{
    Text,
    element::{Group, Rectangle as SVGRectangle, Script, Style, Text as TextElem, Title},
};
use tap::Pipe;
use thiserror::Error;

use crate::{
    blame::Blame,
    style::SizeBy,
    tree::{
        Arena, Frozen, Node, NodeId,
        map::{MapItem, Rectangle, TreemapLayout},
    },
    util::DebugIgnore,
};

mod colors;

pub use colors::{ColorData, ColorMap, Colorizer};

/// A single item as reported by Bloaty.
#[derive(Debug, Clone)]
pub struct BloatyItem<'a> {
    pub(crate) name: Cow<'a, str>,
    pub(crate) vmsize: usize,
    pub(crate) filesize: usize,
}

/// Takes [`BloatyItem`]s and generates a visualizer for their sizes.
#[derive(Clone, Debug)]
pub struct Generator<'a> {
    tree: DebugIgnore<Arena<SizedPathSegment<'a, ()>, Frozen>>,
    color: Colorizer,
    name: Option<&'a str>,
    max_depth: Option<usize>,
    size_by: SizeBy,
    blame: Option<&'a Blame<'a>>,
}

impl<'a> Generator<'a> {
    /// Build a tree from the symbols Bloaty has returned, and create a `Generator` that contains that tree.
    ///
    /// Only symbols selected by one of `namespaces`, if there are any, and by none of `excludes` are kept.
    /// A filter selects the names whose leading segments, split on `split_on`, equal its own.
    /// One ending in `*` selects the names that start with the text before it.
    pub fn new(
        items: &'a [BloatyItem<'a>],
        namespaces: Vec<String>,
        excludes: Vec<String>,
        split_on: &'a [String],
        color: Colorizer,
        size_by: SizeBy,
    ) -> Result<Self, TreeError> {
        let mut tree = Arena::new();
        let root = tree.add(PathSegment::Root { other: () }, None);
        for item in items {
            let name: &'a str = &item.name;
            if !(namespaces.is_empty() || namespaces.iter().any(|ns| selects(ns, name, split_on))) {
                continue;
            }
            if excludes.iter().any(|ns| selects(ns, name, split_on)) {
                continue;
            }
            let mut current = root;
            let mut last = None;
            for part in segments(name, split_on) {
                let existing = tree.children(current).find(|c| c.data().matches(part));
                if let Some(existing) = existing {
                    current = existing.id();
                } else {
                    let start_byte_diff = part.as_ptr() as usize - name.as_ptr() as usize;
                    debug_assert_eq!(&name[start_byte_diff..start_byte_diff + part.len()], part);
                    current = tree.add(
                        PathSegment::Namespace {
                            full: &name[0..start_byte_diff + part.len()],
                            segment: part,
                            other: (),
                        },
                        Some(current),
                    );
                }
                last = Some(current);
            }
            if let Some(last_id) = last {
                tree.get_mut(last_id)
                    .data_mut()
                    .promote(item.vmsize, item.filesize)?;
            }
        }
        let old = tree.clone();
        let tree = tree
            .map(|id, p| {
                let children_size = old
                    .descendants(id)
                    .skip(1)
                    .map(|n| n.data().own_size())
                    .reduce(|a, b| a + b)
                    .unwrap_or_default();
                p.with_children_size(children_size)
            })
            .freeze();
        Ok(Self {
            tree: DebugIgnore(tree),
            color,
            name: None,
            max_depth: None,
            size_by,
            blame: None,
        })
    }

    /// Sets the name that will appear at the top of the generated SVG.
    pub fn set_name(&mut self, name: &'a str) {
        self.name = Some(name);
    }

    /// Sets the commits behind each `path:line` name, for colouring by age and for each box's details.
    pub fn set_blame(&mut self, blame: &'a Blame<'a>) {
        self.blame = Some(blame);
    }

    /// Do not perform layout or generate shapes for symbols deeper than this.
    pub fn set_max_depth(&mut self, max_depth: Option<usize>) {
        self.max_depth = max_depth;
    }

    /// Generates the SVG data as a string.
    #[must_use]
    pub fn generate_string(&self) -> String {
        self.generate_document().to_string()
    }

    /// Generate the output SVG at a given path.
    pub fn write_to_path(&self, path: &Path) -> Result<(), std::io::Error> {
        let doc = self.generate_document();
        svg::save(path, &doc)
    }

    fn generate_document(&self) -> svg::Document {
        fn layout_in<'t: 'a, 'a, S>(
            tree: &'t Arena<SizedPathSegment<'a, ColorData>, S>,
            bounds: Rectangle,
            parent: NodeId,
            size: SizeBy,
        ) -> Vec<MapItem<(&'t SizedPathSegment<'a, ColorData>, NodeId)>> {
            let mut items = tree
                .children(parent)
                .map(|n| n.as_map(size))
                .collect::<Vec<_>>();
            TreemapLayout::layout_items(&mut items, bounds);
            items
        }

        fn recursively_layout_in<'t: 'a, 'a, S>(
            tree: &'t Arena<SizedPathSegment<'a, ColorData>, S>,
            bounds: Rectangle,
            parent: NodeId,
            depth: usize,
            max_depth: Option<usize>,
            size: SizeBy,
        ) -> Vec<MapItem<(&'t SizedPathSegment<'a, ColorData>, NodeId)>> {
            if max_depth.is_some_and(|max| depth >= max) {
                return vec![];
            }
            let children = layout_in(tree, bounds, parent, size);
            let mut descendants = Vec::new();
            for child in &children {
                let id = child.other().1;
                descendants.extend(recursively_layout_in(
                    tree,
                    child.bounds().shrink_by(16., 16.),
                    id,
                    depth + 1,
                    max_depth,
                    size,
                ));
            }
            let mut layout = children;
            layout.extend(descendants);
            layout
        }

        let tree = self.tree.as_ref();
        let tree = self.color.paint_tree(tree, self.blame, self.size_by);

        let bounds = Rectangle::from_points(0., 0., 1180., 900.);
        let items = {
            let root = tree.root_nodes().take(2).collect::<Vec<_>>();
            let [only] = *root else {
                panic!("there should be exactly one root node")
            };
            recursively_layout_in(&tree, bounds, only.id(), 0, self.max_depth, self.size_by)
        };

        let frames = svg::node::element::SVG::new()
            .set("onload", "init(evt)")
            .set("id", "frames")
            .set("x", 10)
            .set("y", 60)
            .set("width", 1180)
            .set("height", 900);
        let frames = items.into_iter().fold(frames, |s, item| {
            let item_bounds = item.bounds();
            let nametype = match item.other().0 {
                crate::generate::PathSegment::Symbol { .. } => "Symbol",
                crate::generate::PathSegment::Namespace { .. } => "Namespace",
                crate::generate::PathSegment::Root { .. } => "Root",
            };
            let child_size = item.other().0.children_size();
            let group = Group::new()
                .set("class", "item")
                .set("x-nametype", nametype)
                .set("x-sv-own-file", item.other().0.own_size().filesize)
                .set("x-sv-own-vm", item.other().0.own_size().vmsize)
                .set("x-sv-child-file", child_size.filesize)
                .set("x-sv-child-vm", child_size.vmsize)
                .set("id", format!("node-{}", item.other().1.as_index()))
                .pipe(|rect| {
                    if let Some(parent) = tree.ancestors(item.other().1).nth(1) {
                        rect.set("x-parent-id", format!("node-{}", parent.id().as_index()))
                    } else {
                        rect
                    }
                })
                .pipe(
                    |group| match self.blame.and_then(|b| b.get(item.other().0.full())) {
                        Some(commit) => group.set("x-sv-blame", commit.to_string()),
                        None => group,
                    },
                )
                .add(Title::new("").add(Text::new(item.other().0.full())))
                .add(
                    SVGRectangle::new()
                        .set("fill", self.color.color_node(item.other().0.other().1))
                        .set("x", item_bounds.x)
                        .set("y", item_bounds.y)
                        .set("x-sv-x", item_bounds.x)
                        .set("x-sv-y", item_bounds.y)
                        .set("width", item_bounds.w)
                        .set("height", item_bounds.h)
                        .set("x-sv-w", item_bounds.w)
                        .set("x-sv-h", item_bounds.h),
                );
            s.add(group)
        });

        svg::Document::new()
            .set("viewBox", (0, 0, 1200, 1078))
            .add(Style::new(include_str!("../include/style.css")))
            .add(Script::new(include_str!("../include/script.js")).set("type", "text/ecmascript"))
            .add(
                TextElem::new("")
                    .add(Text::new(self.name.unwrap_or("")))
                    .set("id", "title")
                    .set("fill", "black")
                    .set("x", "50%")
                    .set("y", 36),
            )
            .add(
                TextElem::new("")
                    .add(Text::new(""))
                    .set("id", "details-type")
                    .set("fill", "black")
                    .set("x", 10)
                    .set("y", 1015),
            )
            .add(
                TextElem::new("")
                    .add(Text::new(""))
                    .set("id", "details-name")
                    .set("fill", "black")
                    .set("x", 10)
                    .set("y", 1038),
            )
            .add(
                TextElem::new("")
                    .add(Text::new(""))
                    .set("id", "details-size")
                    .set("fill", "black")
                    .set("x", 10)
                    .set("y", 1061),
            )
            .add(
                TextElem::new("")
                    .add(Text::new("Reset Zoom"))
                    .set("id", "unzoom")
                    .set("class", "hide")
                    .set("fill", "black")
                    .set("x", 10)
                    .set("y", 24),
            )
            .add(
                TextElem::new("")
                    .add(Text::new("Search"))
                    .set("id", "search")
                    .set("class", "hide")
                    .set("fill", "black")
                    .set("x", 1190)
                    .set("y", 24),
            )
            .add(
                TextElem::new("")
                    .add(Text::new(""))
                    .set("id", "matched")
                    .set("fill", "black")
                    .set("x", 1190)
                    .set("y", 2062),
            )
            .add(frames)
    }
}

fn segments<'s, 'o: 's>(name: &'s str, split_on: &'o [String]) -> impl Iterator<Item = &'s str> {
    let mut parts = Box::new(std::iter::once(name)) as Box<dyn Iterator<Item = &str>>;
    for separator in split_on {
        parts = Box::new(parts.flat_map(move |p| split_outside_angles(p, separator)));
    }
    parts
}

/// Splits `name` on each `separator` that isn't inside `<…>` or right before generic arguments, as in `Vec::<u8>`.
///
/// A name whose brackets don't balance, such as C++'s `operator<`, splits on every `separator`.
fn split_outside_angles<'s>(name: &'s str, separator: &str) -> Vec<&'s str> {
    split_balanced(name, separator.as_bytes()).unwrap_or_else(|| name.split(separator).collect())
}

/// Splits as [`split_outside_angles`] does, or returns `None` for an empty `separator` or a name
/// whose brackets don't balance.
fn split_balanced<'s>(name: &'s str, separator: &[u8]) -> Option<Vec<&'s str>> {
    if separator.is_empty() {
        return None;
    }
    let bytes = name.as_bytes();
    let mut parts = Vec::new();
    let (mut depth, mut start, mut i) = (0, 0, 0);
    while i < bytes.len() {
        if depth == 0
            && bytes[i..].starts_with(separator)
            && !opens_turbofish(&bytes[i + separator.len()..])
        {
            parts.push(&name[start..i]);
            i += separator.len();
            start = i;
            continue;
        }
        depth += angle_step(bytes, i);
        if depth < 0 {
            return None;
        }
        i += 1;
    }
    parts.push(&name[start..]);
    (depth == 0).then_some(parts)
}

/// Whether `rest` opens generic arguments, as in `Vec::<u8>`, rather than an `<impl …>` segment.
fn opens_turbofish(rest: &[u8]) -> bool {
    rest.starts_with(b"<") && !rest.starts_with(b"<impl ")
}

/// How the byte at `i` changes the `<…>` depth. The `>` of `->` closes nothing.
fn angle_step(bytes: &[u8], i: usize) -> isize {
    match bytes[i] {
        b'<' => 1,
        b'>' if i == 0 || bytes[i - 1] != b'-' => -1,
        _ => 0,
    }
}

fn selects(filter: &str, name: &str, split_on: &[String]) -> bool {
    if let Some(prefix) = filter.strip_suffix('*') {
        return name.starts_with(prefix);
    }
    let mut name = segments(name, split_on);
    segments(filter, split_on).all(|segment| name.next() == Some(segment))
}

impl SizeBy {
    /// The node's own size, without its children.
    pub(crate) fn own<T>(self, path: &SizedPathSegment<T>) -> usize {
        let own = path.own_size();
        match self {
            Self::Vmsize => own.vmsize,
            Self::Filesize => own.filesize,
            Self::Totalsize => own.vmsize + own.filesize,
        }
    }

    fn size<T>(self, path: &SizedPathSegment<T>) -> usize {
        let total = path.total_size();
        match self {
            Self::Vmsize => total.vmsize,
            Self::Filesize => total.filesize,
            Self::Totalsize => total.vmsize + total.filesize,
        }
    }
}

impl<'a> Node<SizedPathSegment<'a, ColorData>> {
    fn as_map(&'a self, size: SizeBy) -> MapItem<(&'a SizedPathSegment<'a, ColorData>, NodeId)> {
        MapItem::new(size.size(self.data()) as f64, (self.data(), self.id()))
    }
}

/// Holds size information for a single symbol, as reported by Bloaty.
///
/// Bloaty can discover two different sizes for each symbol: filesize and VM size.
/// * Filesize is the number of bytes that the symbols takes up in the file on disk.
/// * VM size is the number of bytes that the symbol will take up in memory when loaded.
///
/// It is important to note that these sizes can differ. For example, debug symbols may be included in a file but will not be loaded in memory, while there may be regions of memory that do not take space in the file but will be mapped to zero-initialized memory when loaded.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SizeInfo {
    /// Bytes the symbol takes up in memory once loaded.
    pub vmsize: usize,
    /// Bytes the symbol takes up in the file on disk.
    pub filesize: usize,
}

impl std::ops::Add for SizeInfo {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self {
            vmsize: self.vmsize + rhs.vmsize,
            filesize: self.filesize + rhs.filesize,
        }
    }
}

pub(crate) type SizedPathSegment<'a, T> = PathSegment<'a, (SizeInfo, T)>;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathSegment<'a, T> {
    Namespace {
        segment: &'a str,
        full: &'a str,
        other: T,
    },
    Symbol {
        segment: &'a str,
        full: &'a str,
        size: SizeInfo,
        other: T,
    },
    Root {
        other: T,
    },
}

impl<'a, T> PathSegment<'a, T> {
    pub(crate) fn promote(&mut self, vmsize: usize, filesize: usize) -> Result<(), TreeError>
    where
        T: Default,
    {
        match *self {
            Self::Root { .. } => Err(TreeError::PromotedRoot),
            Self::Symbol { full, .. } => Err(TreeError::DuplicateSymbol(full.to_owned())),
            Self::Namespace {
                full,
                segment,
                ref mut other,
            } => {
                *self = Self::Symbol {
                    full,
                    segment,
                    size: SizeInfo { vmsize, filesize },
                    other: std::mem::take(other),
                };
                Ok(())
            }
        }
    }

    pub(crate) fn other(&self) -> &T {
        let (Self::Symbol { other, .. } | Self::Namespace { other, .. } | Self::Root { other }) =
            self;
        other
    }

    pub(crate) fn other_mut(&mut self) -> &mut T {
        let (Self::Symbol { other, .. } | Self::Namespace { other, .. } | Self::Root { other }) =
            self;
        other
    }

    pub(crate) fn matches(&self, segment: &str) -> bool {
        self.segment().is_some_and(|s| s == segment)
    }

    pub(crate) fn segment(&self) -> Option<&str> {
        match self {
            Self::Namespace { segment, .. } | Self::Symbol { segment, .. } => Some(segment),
            Self::Root { .. } => None,
        }
    }

    pub(crate) fn full(&self) -> &str {
        match self {
            Self::Namespace { full, .. } | Self::Symbol { full, .. } => full,
            Self::Root { .. } => "",
        }
    }

    pub(crate) fn own_size(&self) -> SizeInfo {
        match *self {
            Self::Symbol { size, .. } => size,
            _ => SizeInfo::default(),
        }
    }

    fn map<U>(self, f: impl FnOnce(T) -> U) -> PathSegment<'a, U> {
        match self {
            Self::Root { other } => PathSegment::Root { other: f(other) },
            Self::Namespace {
                full,
                segment,
                other,
            } => PathSegment::Namespace {
                full,
                segment,
                other: f(other),
            },
            Self::Symbol {
                full,
                segment,
                size,
                other,
            } => PathSegment::Symbol {
                full,
                segment,
                size,
                other: f(other),
            },
        }
    }
}

impl<'a> PathSegment<'a, ()> {
    pub(crate) fn with_children_size(self, children: SizeInfo) -> SizedPathSegment<'a, ()> {
        match self {
            Self::Namespace {
                full,
                segment,
                other: _,
            } => SizedPathSegment::Namespace {
                full,
                segment,
                other: (children, ()),
            },
            Self::Symbol {
                full,
                segment,
                size,
                other: _,
            } => SizedPathSegment::Symbol {
                full,
                segment,
                size,
                other: (children, ()),
            },
            Self::Root { .. } => SizedPathSegment::Root {
                other: (children, ()),
            },
        }
    }
}

impl<'a, T> SizedPathSegment<'a, T> {
    pub(crate) fn total_size(&self) -> SizeInfo {
        let s = self.own_size();
        let c = self.children_size();
        s + c
    }

    pub(crate) fn children_size(&self) -> SizeInfo {
        self.other().0
    }

    pub(crate) fn map_size<U>(self, f: impl FnOnce(&SizeInfo, T) -> U) -> SizedPathSegment<'a, U> {
        self.map(|(size, other)| (size, f(&size, other)))
    }
}

/// Errors that can occur while constructing the symbol tree.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum TreeError {
    /// The same symbol appeared multiple times.
    ///
    /// This should not happen when using Bloaty's raw output.
    #[error("symbol appears multiple times: {}", .0)]
    DuplicateSymbol(String),
    /// The (internal) root node of the tree was promoted to a symbol.
    ///
    /// This can only happen when using an invalid symbol name (that should be caught earlier anyway).
    #[error("root node cannot be a symbol")]
    PromotedRoot,
}

#[cfg(test)]
mod tests {
    use std::{fmt::Write, sync::LazyLock};

    use proptest::prelude::*;

    use super::*;
    use crate::style::{ColorBy, ColorTheme};

    static COLONS: LazyLock<Vec<String>> = LazyLock::new(|| strings(&["::"]));

    const ITEMS: &[(&str, usize, usize)] = &[
        ("std::io::read", 10, 20),
        ("std::io::write", 5, 0),
        ("std::fmt", 3, 3),
        ("main", 1, 2),
    ];

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn bloaty_items<'a>(items: &[(&'a str, usize, usize)]) -> Vec<BloatyItem<'a>> {
        items
            .iter()
            .map(|&(name, vmsize, filesize)| BloatyItem {
                name: name.into(),
                vmsize,
                filesize,
            })
            .collect()
    }

    fn generator<'a>(
        items: &'a [BloatyItem<'a>],
        namespaces: &[&str],
        excludes: &[&str],
        split_on: &'a [String],
    ) -> Result<Generator<'a>, TreeError> {
        let color = Colorizer::new(ColorTheme::Huebow, ColorMap::None, ColorBy::Random);
        Generator::new(
            items,
            strings(namespaces),
            strings(excludes),
            split_on,
            color,
            SizeBy::Vmsize,
        )
    }

    /// One line per node, indented by depth: segment, total VM/file size and `sym` for symbols.
    fn render(generator: &Generator) -> String {
        fn walk(
            tree: &Arena<SizedPathSegment<'_, ()>, Frozen>,
            id: NodeId,
            depth: usize,
            out: &mut String,
        ) {
            for child in tree.children(id) {
                let segment = child.data();
                let total = segment.total_size();
                let kind = if matches!(segment, PathSegment::Symbol { .. }) {
                    " sym"
                } else {
                    ""
                };
                writeln!(
                    out,
                    "{}{} {}/{}{kind}",
                    "  ".repeat(depth),
                    segment.segment().unwrap(),
                    total.vmsize,
                    total.filesize
                )
                .unwrap();
                walk(tree, child.id(), depth + 1, out);
            }
        }
        let root = generator.tree.root_nodes().next().unwrap().id();
        let mut out = String::new();
        walk(&generator.tree, root, 0, &mut out);
        out
    }

    #[test]
    fn splits_on_the_separator_and_adds_up_sizes() {
        let tree = render(&generator(&bloaty_items(ITEMS), &[], &[], &COLONS).unwrap());
        let expected = concat!(
            "std 18/23\n",
            "  io 15/20\n",
            "    read 10/20 sym\n",
            "    write 5/0 sym\n",
            "  fmt 3/3 sym\n",
            "main 1/2 sym\n",
        );
        assert_eq!(tree, expected);
    }

    #[test]
    fn no_separator_keeps_names_whole() {
        let tree = render(&generator(&bloaty_items(ITEMS), &[], &[], &[]).unwrap());
        let expected = concat!(
            "std::io::read 10/20 sym\n",
            "std::io::write 5/0 sym\n",
            "std::fmt 3/3 sym\n",
            "main 1/2 sym\n",
        );
        assert_eq!(tree, expected);
    }

    #[test]
    fn every_separator_splits() {
        let split = strings(&["::", "."]);
        let items = [("a::b.c", 1, 1), ("a::d", 2, 2)];
        let tree = render(&generator(&bloaty_items(&items), &[], &[], &split).unwrap());
        let expected = concat!("a 3/3\n", "  b 1/1\n", "    c 1/1 sym\n", "  d 2/2 sym\n");
        assert_eq!(tree, expected);
    }

    #[test]
    fn nodes_keep_their_full_name() {
        let items = bloaty_items(ITEMS);
        let generator = generator(&items, &[], &[], &COLONS).unwrap();
        let full = |segment: &str| {
            let node = generator.tree.iter().find(|n| n.data().matches(segment));
            node.unwrap().data().full().to_owned()
        };
        assert_eq!(full("io"), "std::io");
        assert_eq!(full("read"), "std::io::read");
    }

    #[test]
    fn symbol_can_hold_children() {
        let items = [("foo::bar", 2, 2), ("foo", 1, 1)];
        let tree = render(&generator(&bloaty_items(&items), &[], &[], &COLONS).unwrap());
        assert_eq!(tree, "foo 3/3 sym\n  bar 2/2 sym\n");
    }

    #[test]
    fn symbol_listed_first_can_hold_children() {
        let items = [("foo", 1, 1), ("foo::bar", 2, 2)];
        let tree = render(&generator(&bloaty_items(&items), &[], &[], &COLONS).unwrap());
        assert_eq!(tree, "foo 3/3 sym\n  bar 2/2 sym\n");
    }

    #[test]
    fn duplicate_symbol_is_an_error() {
        let items = [("std::fmt", 1, 1), ("std::fmt", 2, 2)];
        let err = generator(&bloaty_items(&items), &[], &[], &COLONS).unwrap_err();
        assert!(matches!(err, TreeError::DuplicateSymbol(ref s) if s == "std::fmt"));
    }

    #[test]
    fn namespace_keeps_only_matches() {
        let tree = render(&generator(&bloaty_items(ITEMS), &["std"], &[], &COLONS).unwrap());
        let expected = concat!(
            "std 18/23\n",
            "  io 15/20\n",
            "    read 10/20 sym\n",
            "    write 5/0 sym\n",
            "  fmt 3/3 sym\n",
        );
        assert_eq!(tree, expected);
    }

    #[test]
    fn each_namespace_keeps_its_matches() {
        let tree =
            render(&generator(&bloaty_items(ITEMS), &["std::io", "main"], &[], &COLONS).unwrap());
        let expected = concat!(
            "std 15/20\n",
            "  io 15/20\n",
            "    read 10/20 sym\n",
            "    write 5/0 sym\n",
            "main 1/2 sym\n",
        );
        assert_eq!(tree, expected);
    }

    #[test]
    fn exclude_drops_matches() {
        let tree = render(&generator(&bloaty_items(ITEMS), &[], &["std::io"], &COLONS).unwrap());
        assert_eq!(tree, "std 3/3\n  fmt 3/3 sym\nmain 1/2 sym\n");
    }

    #[test]
    fn exclude_wins_inside_a_namespace() {
        let tree =
            render(&generator(&bloaty_items(ITEMS), &["std"], &["std::fmt"], &COLONS).unwrap());
        let expected = concat!(
            "std 15/20\n",
            "  io 15/20\n",
            "    read 10/20 sym\n",
            "    write 5/0 sym\n",
        );
        assert_eq!(tree, expected);
    }

    #[test]
    fn trailing_star_matches_a_prefix() {
        let items = [("stdio::init", 1, 1), ("std::fmt", 2, 2), ("main", 4, 4)];
        let kept = render(&generator(&bloaty_items(&items), &["std*"], &[], &COLONS).unwrap());
        assert_eq!(kept, "stdio 1/1\n  init 1/1 sym\nstd 2/2\n  fmt 2/2 sym\n");
        let dropped = render(&generator(&bloaty_items(&items), &[], &["std*"], &COLONS).unwrap());
        assert_eq!(dropped, "main 4/4 sym\n");
    }

    #[test]
    fn namespace_matches_whole_segments() {
        let items = [("std::fmt", 2, 2), ("stdio_init", 1, 1), ("std", 4, 4)];
        let tree = render(&generator(&bloaty_items(&items), &["std"], &[], &COLONS).unwrap());
        assert_eq!(tree, "std 6/6 sym\n  fmt 2/2 sym\n");
    }

    #[test]
    fn exclude_matches_whole_segments() {
        let items = [("std::io", 2, 2), ("std::iovec", 1, 1)];
        let tree = render(&generator(&bloaty_items(&items), &[], &["std::io"], &COLONS).unwrap());
        assert_eq!(tree, "std 1/1\n  iovec 1/1 sym\n");
    }

    #[test]
    fn filter_segments_end_at_every_separator() {
        let split = strings(&["::", "_"]);
        let items = [("std::io_read", 1, 1), ("std::iovec", 2, 2)];
        let tree = render(&generator(&bloaty_items(&items), &["std_io"], &[], &split).unwrap());
        assert_eq!(tree, "std 1/1\n  io 1/1\n    read 1/1 sym\n");
    }

    #[test]
    fn without_a_separator_a_filter_matches_the_whole_name() {
        let items = [("std", 1, 1), ("std::fmt", 2, 2)];
        let tree = render(&generator(&bloaty_items(&items), &["std"], &[], &[]).unwrap());
        assert_eq!(tree, "std 1/1 sym\n");
    }

    fn split<'a>(name: &'a str, split_on: &'a [String]) -> Vec<&'a str> {
        segments(name, split_on).collect()
    }

    #[test]
    fn trait_impl_gets_one_box() {
        let items = [("<a::B as c::D>::f", 1, 1), ("<a::B as c::D>::g", 2, 2)];
        let tree = render(&generator(&bloaty_items(&items), &[], &[], &COLONS).unwrap());
        assert_eq!(tree, "<a::B as c::D> 3/3\n  f 1/1 sym\n  g 2/2 sym\n");
    }

    #[test]
    fn nested_brackets_stay_whole() {
        let name = "<<a::B<c::D>>::e as f::G>::h";
        assert_eq!(split(name, &COLONS), ["<<a::B<c::D>>::e as f::G>", "h"]);
    }

    #[test]
    fn an_arrow_closes_no_bracket() {
        let name = "<fn() -> a::B as c::D>::e";
        assert_eq!(split(name, &COLONS), ["<fn() -> a::B as c::D>", "e"]);
    }

    #[test]
    fn every_separator_keeps_brackets_whole() {
        let split_on = strings(&["::", "."]);
        assert_eq!(
            split("a.b<c.d as e::F>::g", &split_on),
            ["a", "b<c.d as e::F>", "g"]
        );
    }

    #[test]
    fn turbofish_stays_on_its_segment() {
        assert_eq!(
            split("a::B::<c::D>::new", &COLONS),
            ["a", "B::<c::D>", "new"]
        );
        assert_eq!(split("a::f::<>", &COLONS), ["a", "f::<>"]);
    }

    #[test]
    fn impl_block_is_its_own_segment() {
        assert_eq!(
            split("a::b::<impl c::D for e::F>::g", &COLONS),
            ["a", "b", "<impl c::D for e::F>", "g"]
        );
    }

    #[test]
    fn filter_matches_names_with_brackets() {
        let items = [
            ("a::<impl b::C for d::E>::f", 1, 1),
            ("<a::B as c::D>::g", 2, 2),
        ];
        let tree = render(&generator(&bloaty_items(&items), &["a"], &[], &COLONS).unwrap());
        assert_eq!(tree, "a 1/1\n  <impl b::C for d::E> 1/1\n    f 1/1 sym\n");
    }

    #[test]
    fn empty_separator_splits_like_str_split() {
        let split_on = strings(&[""]);
        assert_eq!(split("a::b", &split_on), ["", "a", ":", ":", "b", ""]);
    }

    proptest! {
        #[test]
        fn segments_are_in_order_slices_of_the_name(
            name in "[ab:<>\\- é]{0,24}",
            separator in prop::sample::select(vec!["::", ":", "a", "<", "-", ""]),
        ) {
            let split_on = strings(&[separator]);
            let parts = split(&name, &split_on);
            prop_assert_eq!(parts.join(separator), name.as_str());
            let mut end = 0;
            for part in parts {
                let start = part.as_ptr() as usize - name.as_ptr() as usize;
                prop_assert!(start >= end);
                prop_assert_eq!(&name[start..start + part.len()], part);
                end = start + part.len();
            }
        }
    }

    #[test]
    fn unbalanced_names_split_on_every_separator() {
        assert_eq!(
            split("a::operator<(b::C)", &COLONS),
            ["a", "operator<(b", "C)"]
        );
        assert_eq!(
            split("a::operator>(b::C)", &COLONS),
            ["a", "operator>(b", "C)"]
        );
    }
}
