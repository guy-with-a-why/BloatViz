use std::collections::HashMap;

use rand::{SeedableRng, seq::SliceRandom};
use strum::{EnumIter, IntoStaticStr, VariantNames};
use suggest::Suggest;
use tap::Conv;

use crate::{
    blame::Blame,
    generate::{PathSegment, SizeInfo, SizedPathSegment},
    style::{ColorBy, ColorTheme, SizeBy},
    tree::{Arena, Node},
};

/// Determines what color to assign to the area associated with each symbol.
///
/// Handles theme (including reversing), coloring method and color mapping.
#[derive(Debug, Clone, Copy)]
pub struct Colorizer {
    theme: ColorTheme,
    reversed: bool,
    map: ColorMap,
    method: ColorBy,
}

/// How to map a symbol's "value" to a position on the gradient.
///
/// Through the [coloring method][ColorBy], each node gets assigned a "value" (which will be in the range 0-1, inclusive). These "values" then need to be mapped onto the color gradient, and this provides options on how to perform that mapping.
#[derive(Debug, Clone, Copy, VariantNames, EnumIter, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
#[non_exhaustive]
pub enum ColorMap {
    /// Perform no transformations.
    None,
    /// Linearly rescale such that `min_value -> 0` and `max_value -> 1`.
    Rescale,
    /// Separate (non-linearly) each value such that all differences between adjacent values are equal.
    Uniform,
    /// Perform a [rescale][Self::Rescale], followed by squaring each value. This has the effect of increasing contrast for high values while decreasing it for low ones.
    Square,
    /// Perform a [rescale][Self::Rescale], followed by square rooting each value. This has the opposite effect of [`Square`][Self::Square].
    Sqrt,
}

impl ColorMap {
    pub(crate) fn parse(s: String) -> Result<Self, String> {
        use strum::{IntoEnumIterator, VariantNames};
        if let Some(i) = Self::VARIANTS.iter().position(|p| *p == s) {
            let e = Self::iter().nth(i).expect("valid index");
            debug_assert_eq!(s, e.conv::<&'static str>());
            Ok(e)
        } else if let Some(sugg) = Self::VARIANTS.suggest(&s) {
            Err(format!("did you mean '{sugg}'?"))
        } else {
            Err("unknown color map".to_owned())
        }
    }
}

impl Colorizer {
    /// Create a new `Colorizer`.
    ///
    /// By default, the theme is not reversed.
    #[must_use]
    pub fn new(theme: ColorTheme, map: ColorMap, method: ColorBy) -> Self {
        Self {
            theme,
            reversed: false,
            map,
            method,
        }
    }

    /// Sets whether the theme is reversed.
    #[must_use]
    pub fn reverse(self, reversed: bool) -> Self {
        Self { reversed, ..self }
    }

    /// Returns a CSS color representation for the data.
    ///
    /// A node with no value is grey.
    #[must_use]
    pub fn color_node(&self, data: ColorData) -> String {
        let Some(value) = data.0.value() else {
            return UNKNOWN.to_owned();
        };
        match self.theme {
            ColorTheme::Huebow => {
                format!("hsl({} 60% 60%)", value * 360.)
            }
            ColorTheme::Colorous(other) => {
                let c = match data.0.reversed(self.reversed) {
                    InnerColorData::Rational { num, denom } => other.eval_rational(num, denom),
                    InnerColorData::Real(f) => other.eval_continuous(f),
                    InnerColorData::Unknown => return UNKNOWN.to_owned(),
                };
                format!("rgb({} {} {})", c.r, c.g, c.b)
            }
        }
    }

    pub(super) fn paint_tree<'t, S>(
        self,
        tree: Arena<&'t SizedPathSegment<()>, S>,
        blame: Option<&Blame<'_>>,
        size_by: SizeBy,
    ) -> Arena<SizedPathSegment<'t, ColorData>, S> {
        let mut tree = match self.method {
            ColorBy::Random => {
                let mut rng = rand::rngs::StdRng::seed_from_u64(0);
                let ids_len = tree.len();
                let mut ids = (0..ids_len).collect::<Vec<_>>();
                ids.shuffle(&mut rng);
                tree.map(move |_, p| {
                    p.clone().map_size(|_, _| {
                        ColorData(InnerColorData::Rational {
                            num: ids
                                .pop()
                                .expect("only called if `ids` is non-empty (tree has nodes)"),
                            denom: ids_len - 1,
                        })
                    })
                })
            }
            ColorBy::Depth => {
                let tree_depths = tree
                    .iter()
                    .map(|node| (node.id(), tree.ancestors(node.id()).count()))
                    .collect::<HashMap<_, _>>();
                let max_depth = tree_depths.values().max().copied().unwrap_or(1);
                tree.map(|id, p| {
                    let i = *tree_depths.get(&id).expect("node is in tree");
                    p.clone().map_size(|_, _| {
                        ColorData(InnerColorData::Rational {
                            num: i,
                            denom: max_depth,
                        })
                    })
                })
            }
            ColorBy::Characters => {
                let c_tree = tree.map(|_, p| {
                    let count = p.full().chars().count();
                    p.clone().map_size(|_, _| count)
                });
                let max = c_tree.iter().map(|n| n.data().other().1).max().unwrap_or(1);
                c_tree.map(|_, p| {
                    p.map_size(|_, count| {
                        ColorData(InnerColorData::Rational {
                            num: count,
                            denom: max,
                        })
                    })
                })
            }
            ColorBy::SpecialCharacters => {
                let sc_tree = tree.map(|_, p| {
                    let count = crate::util::special_characters(p.full());
                    p.clone().map_size(|_, _| count)
                });
                let max = sc_tree
                    .iter()
                    .map(|n| n.data().other().1)
                    .max()
                    .unwrap_or(1);
                sc_tree.map(|_, p| {
                    p.map_size(|_, count| {
                        ColorData(InnerColorData::Rational {
                            num: count,
                            denom: max,
                        })
                    })
                })
            }
            ColorBy::Vmsize => {
                let max_size = tree
                    .iter()
                    .map(|p| p.data().total_size().vmsize)
                    .max()
                    .unwrap_or(1);

                tree.map(|_, p| {
                    p.clone().map_size(|s, _| {
                        ColorData(InnerColorData::Rational {
                            num: s.vmsize,
                            denom: max_size,
                        })
                    })
                })
            }
            ColorBy::Filesize => {
                let max_size = tree
                    .iter()
                    .map(|p| p.data().total_size().filesize)
                    .max()
                    .unwrap_or(1);

                tree.map(|_, p| {
                    p.clone().map_size(|s, _| {
                        ColorData(InnerColorData::Rational {
                            num: s.filesize,
                            denom: max_size,
                        })
                    })
                })
            }
            ColorBy::Totalsize => {
                let max_size = tree
                    .iter()
                    .map(|p: &Node<&PathSegment<'_, (SizeInfo, ())>>| {
                        let s = p.data().total_size();
                        s.vmsize + s.filesize
                    })
                    .max()
                    .unwrap_or(1);

                tree.map(|_, p| {
                    p.clone().map_size(|s, _| {
                        ColorData(InnerColorData::Rational {
                            num: s.vmsize + s.filesize,
                            denom: max_size,
                        })
                    })
                })
            }
            ColorBy::Age => {
                let ages = tree
                    .iter()
                    .map(|node| {
                        let (sum, weight) = tree
                            .descendants(node.id())
                            .filter_map(|n| {
                                let commit = blame?.get(n.data().full())?;
                                Some((commit.time as f64, size_by.own(n.data()) as f64))
                            })
                            .fold((0., 0.), |(sum, weight), (time, w)| {
                                (sum + time * w, weight + w)
                            });
                        (node.id(), (weight > 0.).then(|| sum / weight))
                    })
                    .collect::<HashMap<_, _>>();
                let known = || ages.values().flatten().copied();
                let oldest = known().min_by(f64::total_cmp).unwrap_or_default();
                let span = known().max_by(f64::total_cmp).unwrap_or_default() - oldest;
                tree.map(|id, p| {
                    let age = ages.get(&id).copied().flatten();
                    p.clone().map_size(|_, _| {
                        ColorData(age.map_or(InnerColorData::Unknown, |a| {
                            InnerColorData::Real(if span > 0. { (a - oldest) / span } else { 0.5 })
                        }))
                    })
                })
            }
        };

        // Colormap - rescale/normalize color range
        let mut all_cols = tree
            .iter_mut()
            .map(|i| &mut i.data_mut().other_mut().1)
            .filter_map(|col| {
                let value = col.0.value()?;
                Some((col, value))
            })
            .collect::<Vec<_>>();

        if let Some(min) = all_cols.iter().map(|c| c.1).min_by(f64::total_cmp) {
            let max = all_cols
                .iter()
                .map(|c| c.1)
                .max_by(f64::total_cmp)
                .expect("iterator is non-empty");
            if matches!(
                self.map,
                ColorMap::Rescale | ColorMap::Square | ColorMap::Sqrt
            ) {
                let diff = max - min;
                if diff != 0. {
                    for (col, value) in &mut all_cols {
                        *value = (*value - min) / diff;
                        col.0 = InnerColorData::Real(*value);
                    }
                }
            }
            match self.map {
                ColorMap::None => { /* Do nothing! */ }
                ColorMap::Rescale => { /* Handled above */ }
                ColorMap::Uniform => {
                    all_cols.sort_unstable_by(|a, b| f64::total_cmp(&a.1, &b.1));
                    let len = all_cols.len();
                    for (i, (col, _)) in all_cols.into_iter().enumerate() {
                        col.0 = InnerColorData::Rational {
                            num: i,
                            denom: len - 1,
                        }
                    }
                }
                ColorMap::Square => {
                    for (col, value) in all_cols {
                        col.0 = InnerColorData::Real(value.powi(2));
                    }
                }
                ColorMap::Sqrt => {
                    for (col, value) in all_cols {
                        col.0 = InnerColorData::Real(value.sqrt());
                    }
                }
            }
        }
        tree
    }
}

/// An opaque type representing the "value" of a node[^1], which influences how it is colored.
///
/// [^1]: For a more in-depth explanation of a node's "value", see [`ColorMap`].
#[derive(Debug, Clone, Copy)]
pub struct ColorData(InnerColorData);

#[derive(Debug, Clone, Copy)]
enum InnerColorData {
    Rational { num: usize, denom: usize },
    Real(f64),
    Unknown,
}

const UNKNOWN: &str = "rgb(200 200 200)";

impl InnerColorData {
    fn value(&self) -> Option<f64> {
        match *self {
            Self::Rational { num, denom } => {
                if denom == 0 {
                    assert_eq!(num, 0);
                    return Some(0.);
                }
                Some(num as f64 / denom as f64)
            }
            Self::Real(f) => Some(f),
            Self::Unknown => None,
        }
    }

    fn reversed(self, reversed: bool) -> Self {
        if !reversed {
            return self;
        }
        match self {
            Self::Rational { num, denom } => Self::Rational {
                num: denom - num,
                denom,
            },
            Self::Real(f) => Self::Real(1. - f),
            Self::Unknown => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{BloatyItem, Generator};

    /// Paints the tree built from `names` split on `::` and returns each node's value in insertion order, root first.
    fn values(names: &[&str], by: ColorBy, map: ColorMap) -> Vec<f64> {
        let split = vec!["::".to_owned()];
        let items = names
            .iter()
            .map(|&name| BloatyItem {
                name: name.into(),
                vmsize: 1,
                filesize: 1,
            })
            .collect::<Vec<_>>();
        let colorizer = Colorizer::new(ColorTheme::Huebow, map, by);
        let generator =
            Generator::new(&items, vec![], vec![], &split, colorizer, SizeBy::Vmsize).unwrap();
        let painted = colorizer.paint_tree(generator.tree.as_ref(), None, SizeBy::Vmsize);
        painted
            .iter()
            .map(|n| n.data().other().1.0.value().unwrap())
            .collect()
    }

    fn assert_close(got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-12, "{got:?} vs {want:?}");
        }
    }

    /// Depths 1 to 4 give raw values of 1/4, 1/2, 3/4 and 1.
    const CHAIN: &[&str] = &["a::b::c"];

    /// Name lengths 0, 1, 5 and 11 give uneven raw values of 0, 1/11, 5/11 and 1.
    const UNEVEN: &[&str] = &["a::bb::cccc"];

    #[test]
    fn none_keeps_raw_values() {
        let got = values(CHAIN, ColorBy::Depth, ColorMap::None);
        assert_close(&got, &[0.25, 0.5, 0.75, 1.]);
    }

    #[test]
    fn rescale_stretches_to_zero_and_one() {
        let got = values(CHAIN, ColorBy::Depth, ColorMap::Rescale);
        assert_close(&got, &[0., 1. / 3., 2. / 3., 1.]);
    }

    #[test]
    fn square_squares_rescaled_values() {
        let got = values(CHAIN, ColorBy::Depth, ColorMap::Square);
        assert_close(&got, &[0., 1. / 9., 4. / 9., 1.]);
    }

    #[test]
    fn sqrt_roots_rescaled_values() {
        let got = values(CHAIN, ColorBy::Depth, ColorMap::Sqrt);
        assert_close(&got, &[0., (1f64 / 3.).sqrt(), (2f64 / 3.).sqrt(), 1.]);
    }

    #[test]
    fn uniform_spaces_values_evenly_by_rank() {
        let raw = values(UNEVEN, ColorBy::Characters, ColorMap::None);
        assert_close(&raw, &[0., 1. / 11., 5. / 11., 1.]);
        let got = values(UNEVEN, ColorBy::Characters, ColorMap::Uniform);
        assert_close(&got, &[0., 1. / 3., 2. / 3., 1.]);
    }

    #[test]
    fn rescale_leaves_equal_values_alone() {
        let got = values(&[], ColorBy::Depth, ColorMap::Rescale);
        assert_close(&got, &[1.]);
    }

    #[test]
    fn uniform_puts_a_lone_node_at_zero() {
        let got = values(&[], ColorBy::Depth, ColorMap::Uniform);
        assert_close(&got, &[0.]);
    }

    /// Paints `(name, size)` items by age and returns each node's value in insertion order, root first.
    fn ages(items: &[(&str, usize)], blame: &Blame<'_>, map: ColorMap) -> Vec<Option<f64>> {
        let items = items
            .iter()
            .map(|&(name, size)| (name, size, size))
            .collect::<Vec<_>>();
        ages_by(&items, blame, map, SizeBy::Vmsize)
    }

    /// As [`ages`], with `(name, vmsize, filesize)` items, weighted by `size_by`.
    fn ages_by(
        items: &[(&str, usize, usize)],
        blame: &Blame<'_>,
        map: ColorMap,
        size_by: SizeBy,
    ) -> Vec<Option<f64>> {
        let split = vec!["::".to_owned()];
        let items = items
            .iter()
            .map(|&(name, vmsize, filesize)| BloatyItem {
                name: name.into(),
                vmsize,
                filesize,
            })
            .collect::<Vec<_>>();
        let colorizer = Colorizer::new(ColorTheme::Huebow, map, ColorBy::Age);
        let generator = Generator::new(&items, vec![], vec![], &split, colorizer, size_by).unwrap();
        let painted = colorizer.paint_tree(generator.tree.as_ref(), Some(blame), size_by);
        painted
            .iter()
            .map(|n| n.data().other().1.0.value())
            .collect()
    }

    #[test]
    fn age_is_the_size_weighted_mean_and_untracked_nodes_have_none() {
        let blame = Blame::from_times(&[("a::x", 0), ("a::y", 400)]);
        for map in [ColorMap::None, ColorMap::Rescale] {
            let got = ages(&[("a::x", 3), ("a::y", 1), ("b::z", 1)], &blame, map);
            assert_eq!(
                got,
                [Some(0.25), Some(0.25), Some(0.), Some(1.), None, None],
                "{map:?}"
            );
        }
    }

    #[test]
    fn age_weights_lines_by_the_layout_size() {
        let blame = Blame::from_times(&[("a::x", 0), ("a::y", 400)]);
        let items = [("a::x", 3, 1), ("a::y", 1, 3)];
        let by_vm = ages_by(&items, &blame, ColorMap::None, SizeBy::Vmsize);
        let by_file = ages_by(&items, &blame, ColorMap::None, SizeBy::Filesize);
        assert_eq!(by_vm[1], Some(0.25));
        assert_eq!(by_file[1], Some(0.75));
    }

    #[test]
    fn one_commit_time_sits_mid_scale() {
        let blame = Blame::from_times(&[("a::x", 100), ("a::y", 100)]);
        let got = ages(&[("a::x", 1), ("a::y", 1)], &blame, ColorMap::None);
        assert!(got.iter().all(|v| *v == Some(0.5)), "{got:?}");
    }

    #[test]
    fn unknown_data_is_grey_in_every_theme() {
        let colorizer = Colorizer::new(
            ColorTheme::Colorous(crate::style::ColorousGradient::Viridis),
            ColorMap::None,
            ColorBy::Age,
        )
        .reverse(true);
        assert_eq!(
            colorizer.color_node(ColorData(InnerColorData::Unknown)),
            UNKNOWN
        );
    }

    #[test]
    fn age_without_blame_leaves_every_node_unknown() {
        let colorizer = Colorizer::new(ColorTheme::Huebow, ColorMap::Uniform, ColorBy::Age);
        let split = vec!["::".to_owned()];
        let items = vec![BloatyItem {
            name: "a".into(),
            vmsize: 1,
            filesize: 1,
        }];
        let generator =
            Generator::new(&items, vec![], vec![], &split, colorizer, SizeBy::Vmsize).unwrap();
        let painted = colorizer.paint_tree(generator.tree.as_ref(), None, SizeBy::Vmsize);
        for node in painted.iter() {
            assert_eq!(colorizer.color_node(node.data().other().1), UNKNOWN);
        }
    }

    #[test]
    fn rescale_keeps_ties_tied() {
        let got = values(&["a", "b"], ColorBy::Depth, ColorMap::Rescale);
        assert_close(&got, &[0., 1., 1.]);
    }
}
