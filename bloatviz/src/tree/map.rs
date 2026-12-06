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

    /// Lays out `items`, sorted by descending size, as a squarified treemap.
    fn layout_items_at<T>(items: &mut [MapItem<T>], bounds: Rectangle) {
        if items.is_empty() {
            return;
        }

        let total = Self::total_item_size(items);
        let is_tall = bounds.w < bounds.h;
        let (long, short) = if is_tall {
            (bounds.h, bounds.w)
        } else {
            (bounds.w, bounds.h)
        };
        let largest = items[0].size / total;
        // The worse aspect ratio of a row's largest and smallest boxes.
        let worst = |smallest: &MapItem<T>, share: f64| {
            norm_aspect(long, short, largest, share).max(norm_aspect(
                long,
                short,
                smallest.size / total,
                share,
            ))
        };

        let mut len = 1;
        let mut share = largest;
        while len < items.len() {
            let next = share + items[len].size / total;
            if worst(&items[len], next) > worst(&items[len - 1], share) {
                break;
            }
            len += 1;
            share = next;
        }

        let (mut row, mut rest) = (bounds, bounds);
        if is_tall {
            row.h = bounds.h * share;
            rest.y += row.h;
            rest.h -= row.h;
        } else {
            row.w = bounds.w * share;
            rest.x += row.w;
            rest.w -= row.w;
        }
        let (before, after) = items.split_at_mut(len);
        // The row runs along the shorter side of `bounds`.
        Self::layout_row(before, row, is_tall);
        Self::layout_items_at(after, rest);
    }

    fn layout_row<T>(items: &mut [MapItem<T>], bounds: Rectangle, is_horizontal: bool) {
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
    items.sort_by(|a, b| b.size.total_cmp(&a.size));
}

fn norm_aspect(big: f64, small: f64, a: f64, b: f64) -> f64 {
    let x = (big * b) / (small * a / b);
    x.max(x.recip())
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

    /// Checks that each box takes its item's share of `bounds`.
    fn assert_areas_match(sizes: &[f64], bounds: Rectangle) -> Result<(), TestCaseError> {
        let boxes = layout(sizes, bounds);
        let total = sizes.iter().sum::<f64>();
        prop_assert_eq!(boxes.len(), sizes.len());
        for (size, b) in sizes.iter().zip(boxes) {
            let want = size / total * bounds.w * bounds.h;
            prop_assert!(
                (b.w * b.h - want).abs() <= 1e-6 * want,
                "size {size} got {b:?}, wanted area {want}"
            );
        }
        Ok(())
    }

    fn assert_boxes(sizes: &[f64], bounds: Rectangle, want: &[(f64, f64, f64, f64)]) {
        let got = layout(sizes, bounds);
        assert_eq!(got.len(), want.len());
        for (b, &(x, y, w, h)) in got.iter().zip(want) {
            let off = [b.x - x, b.y - y, b.w - w, b.h - h];
            assert!(
                off.iter().all(|d| d.abs() < 1e-9),
                "{got:?} is not {want:?}"
            );
        }
    }

    #[test]
    fn unequal_items_take_their_share_of_the_area() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_areas_match(&[5., 4., 3.], bounds).unwrap();
    }

    #[test]
    fn equal_items_take_equal_areas() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_areas_match(&[5., 5., 5.], bounds).unwrap();
    }

    #[test]
    fn two_equal_items_split_what_the_largest_leaves() {
        let bounds = Rectangle::from_points(0., 0., 100., 100.);
        assert_areas_match(&[2., 1., 1.], bounds).unwrap();
    }

    #[test]
    fn the_example_from_the_squarified_paper() {
        let (a, b) = (12. / 7., 9. / 7.);
        assert_boxes(
            &[6., 6., 4., 3., 2., 2., 1.],
            Rectangle::from_points(0., 0., 6., 4.),
            &[
                (0., 0., 3., 2.),
                (0., 2., 3., 2.),
                (3., 0., a, 7. / 3.),
                (3. + a, 0., b, 7. / 3.),
                (3., 7. / 3., 1.2, 5. / 3.),
                (4.2, 7. / 3., 1.2, 5. / 3.),
                (5.4, 7. / 3., 0.6, 5. / 3.),
            ],
        );
    }

    #[test]
    fn a_row_is_judged_by_its_smallest_box_too() {
        assert_boxes(
            &[12., 5., 3.],
            Rectangle::from_points(0., 0., 100., 100.),
            &[
                (0., 0., 60., 100.),
                (60., 0., 40., 62.5),
                (60., 62.5, 40., 37.5),
            ],
        );
    }

    #[test]
    fn a_row_runs_along_the_shorter_side() {
        assert_boxes(
            &[1., 1., 1., 1.],
            Rectangle::from_points(0., 0., 100., 200.),
            &[
                (0., 0., 50., 100.),
                (50., 0., 50., 100.),
                (0., 100., 100., 50.),
                (0., 150., 100., 50.),
            ],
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
        fn box_areas_match_their_sizes(
            sizes in prop::collection::vec(1u32..1_000_000, 1..64),
            w in 1.0..2000.0f64,
            h in 1.0..2000.0f64,
        ) {
            let sizes = sizes.into_iter().map(f64::from).collect::<Vec<_>>();
            assert_areas_match(&sizes, Rectangle::from_points(0., 0., w, h))?;
        }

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
