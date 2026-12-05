//! A treemap implementation
//!
//! Modified from the original [treemap-rs](https://github.com/bacongobbler/treemap-rs/)
//!
//! Adapted to add payload support to nodes, which is used for storing
//! ColorData and labels

#[derive(Debug, PartialEq, Copy, Clone)]
pub(crate) struct Rectangle {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Default for Rectangle {
    fn default() -> Self {
        Self::new()
    }
}

impl Rectangle {
    pub(crate) fn new() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }

    pub(crate) fn from_points(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub(crate) fn shrink_by(self, dw: f64, dh: f64) -> Self {
        let new_w = if self.w < dw {
            self.w
        } else {
            (self.w - dw).max(dw)
        };
        let new_h = if self.h < dh {
            self.h
        } else {
            (self.h - dh).max(dh)
        };
        Self {
            x: self.x + (self.w - new_w) / 2.,
            y: self.y + (self.h - new_h) / 2.,
            w: new_w,
            h: new_h,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct MapItem<T> {
    size: f64,
    bounds: Rectangle,
    other: T,
}

impl<T> MapItem<T> {
    pub(crate) fn new(size: f64, other: T) -> Self {
        MapItem {
            size,
            bounds: Rectangle::new(),
            other,
        }
    }

    pub(crate) fn other(&self) -> &T {
        &self.other
    }

    pub(crate) fn bounds(&self) -> Rectangle {
        self.bounds
    }
}

/// Responsible for carrying out the treemap algorithms (used for layout when generating an SVG)
pub(crate) struct TreemapLayout;

impl TreemapLayout {
    /// Removes the items without a positive size and lays out the rest within `bounds`.
    pub(crate) fn layout_items<T>(items: &mut Vec<MapItem<T>>, bounds: Rectangle) {
        items.retain(|item| item.size > 0.0);
        sort_descending(items);
        Self::layout_items_at(items, bounds);
    }

    fn layout_items_at<T>(items: &mut [MapItem<T>], bounds: Rectangle) {
        if items.len() <= 2 {
            Self::layout_row(items, bounds);
            return;
        }

        let total = Self::total_item_size(&items[0..items.len() - 1]);
        let mut mid = 0;
        let a = items[0].size / total;
        let mut b = a;

        let (mid, rect, rect2) = if bounds.w < bounds.h {
            // height/width
            while mid < items.len() {
                let aspect = norm_aspect(bounds.h, bounds.w, a, b);
                let q = items[mid].size / total;
                if norm_aspect(bounds.h, bounds.w, a, b + q) > aspect {
                    break;
                }
                mid += 1;
                b += q;
            }
            (
                mid,
                Rectangle::from_points(bounds.x, bounds.y, bounds.w, bounds.h * b),
                Rectangle::from_points(
                    bounds.x,
                    bounds.y + bounds.h * b,
                    bounds.w,
                    bounds.h * (1.0 - b),
                ),
            )
        } else {
            // width/height
            while mid < items.len() {
                let aspect = norm_aspect(bounds.w, bounds.h, a, b);
                let q = items[mid].size / total;
                if norm_aspect(bounds.w, bounds.h, a, b + q) > aspect {
                    break;
                }
                mid += 1;
                b += q;
            }
            (
                mid,
                Rectangle::from_points(bounds.x, bounds.y, bounds.w * b, bounds.h),
                Rectangle::from_points(
                    bounds.x + bounds.w * b,
                    bounds.y,
                    bounds.w * (1.0 - b),
                    bounds.h,
                ),
            )
        };
        if mid < items.len() {
            let (before, after) = items.split_at_mut(mid + 1);
            Self::layout_row(before, rect);
            Self::layout_items_at(after, rect2);
        }
    }

    fn layout_row<T>(items: &mut [MapItem<T>], bounds: Rectangle) {
        let is_horizontal = bounds.w > bounds.h;
        let total = Self::total_item_size(items);
        let mut a = 0.0;

        for item in items {
            let mut r = Rectangle::new();
            let b = item.size / total;

            if is_horizontal {
                r.x = bounds.x + bounds.w * a;
                r.w = bounds.w * b;
                r.y = bounds.y;
                r.h = bounds.h;
            } else {
                r.x = bounds.x;
                r.w = bounds.w;
                r.y = bounds.y + bounds.h * a;
                r.h = bounds.h * b;
            }
            item.bounds = r;
            a += b;
        }
    }

    fn total_item_size<T>(items: &[MapItem<T>]) -> f64 {
        items.iter().map(|i| i.size).sum()
    }
}

fn sort_descending<T>(items: &mut [MapItem<T>]) {
    items.sort_by(|a, b| {
        b.size
            .partial_cmp(&a.size)
            .expect("sizes should be comparable (i.e. non-NaN, non-inf)")
    });
}

fn norm_aspect(big: f64, small: f64, a: f64, b: f64) -> f64 {
    let x = aspect(big, small, a, b);
    if x < 1.0 {
        return 1.0 / x;
    }
    x
}

fn aspect(big: f64, small: f64, a: f64, b: f64) -> f64 {
    (big * b) / (small * a / b)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Lays out `sizes` and returns each item's box in input order.
    fn layout(sizes: &[f64], bounds: Rectangle) -> Vec<Rectangle> {
        let mut items = sizes
            .iter()
            .enumerate()
            .map(|(i, &size)| MapItem::new(size, i))
            .collect::<Vec<_>>();
        TreemapLayout::layout_items(&mut items, bounds);
        items.sort_by_key(|item| *item.other());
        items.iter().map(MapItem::bounds).collect()
    }

    #[test]
    fn one_item_fills_the_bounds() {
        let bounds = Rectangle::from_points(10., 20., 100., 50.);
        assert_eq!(layout(&[7.], bounds), [bounds]);
    }

    #[test]
    fn two_items_split_the_longer_side_by_size() {
        let bounds = Rectangle::from_points(0., 0., 100., 50.);
        assert_eq!(
            layout(&[1., 3.], bounds),
            [
                Rectangle::from_points(75., 0., 25., 50.),
                Rectangle::from_points(0., 0., 75., 50.),
            ]
        );
    }

    #[test]
    fn tall_bounds_stack_items_by_size() {
        let bounds = Rectangle::from_points(0., 0., 50., 100.);
        assert_eq!(
            layout(&[1., 3.], bounds),
            [
                Rectangle::from_points(0., 75., 50., 25.),
                Rectangle::from_points(0., 0., 50., 75.),
            ]
        );
    }

    #[test]
    fn two_zero_items_draw_no_box() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_eq!(layout(&[0., 0.], bounds), []);
    }

    #[test]
    fn three_zero_items_draw_no_box() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_eq!(layout(&[0., 0., 0.], bounds), []);
    }

    #[test]
    fn zero_items_leave_the_bounds_to_the_rest() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_eq!(layout(&[5., 0., 0., 0.], bounds), [bounds]);
    }

    #[test]
    fn shrink_keeps_the_box_centred() {
        let shrunk = Rectangle::from_points(0., 0., 100., 50.).shrink_by(16., 16.);
        assert_eq!(shrunk, Rectangle::from_points(8., 8., 84., 34.));
    }

    #[test]
    fn shrink_leaves_a_side_narrower_than_the_margin() {
        let narrow = Rectangle::from_points(0., 0., 10., 100.).shrink_by(16., 16.);
        assert_eq!(narrow, Rectangle::from_points(0., 8., 10., 84.));
    }

    #[test]
    fn shrink_stops_at_the_margin() {
        let short = Rectangle::from_points(0., 0., 100., 20.).shrink_by(16., 16.);
        assert_eq!(short, Rectangle::from_points(8., 2., 84., 16.));
    }

    fn overlap(a: Rectangle, b: Rectangle) -> f64 {
        let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
        let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
        w.max(0.) * h.max(0.)
    }

    proptest! {
        #[test]
        fn layout_fills_its_bounds(
            sizes in prop::collection::vec(1u32..u32::MAX, 1..64),
            x in -1000.0..1000.0f64,
            y in -1000.0..1000.0f64,
            w in 1.0..2000.0f64,
            h in 1.0..2000.0f64,
        ) {
            let bounds = Rectangle::from_points(x, y, w, h);
            let sizes = sizes.into_iter().map(f64::from).collect::<Vec<_>>();
            let boxes = layout(&sizes, bounds);
            let edge = 1e-9 * w.max(h).max(x.abs()).max(y.abs());
            let area = 1e-9 * w * h;

            for b in &boxes {
                prop_assert!(b.w > 0. && b.h > 0., "empty box {b:?}");
                prop_assert!(b.x >= x - edge && b.y >= y - edge, "box {b:?} outside {bounds:?}");
                prop_assert!(
                    b.x + b.w <= x + w + edge && b.y + b.h <= y + h + edge,
                    "box {b:?} outside {bounds:?}"
                );
            }
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    prop_assert!(overlap(*a, *b) <= area, "{a:?} overlaps {b:?}");
                }
            }
            let covered = boxes.iter().map(|b| b.w * b.h).sum::<f64>();
            prop_assert!((covered - w * h).abs() <= area, "boxes cover {covered} of {}", w * h);
        }
    }
}
