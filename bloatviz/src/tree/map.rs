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
    pub(crate) fn layout_items<T>(items: &mut [MapItem<T>], bounds: Rectangle) {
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
