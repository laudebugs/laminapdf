//! Rectangles in plain points, top-left page space, for the detector's arithmetic.

use laminapdf_model::{Pt, RectPt};

/// How far apart two edges may be and still be one (points).
pub(crate) const TOL: f64 = 1.5;

/// A rectangle with `x0 <= x1` and `y0 <= y1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct R {
    pub(crate) x0: f64,
    pub(crate) y0: f64,
    pub(crate) x1: f64,
    pub(crate) y1: f64,
}

impl R {
    pub(crate) fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    pub(crate) fn from_rect(r: &RectPt) -> Self {
        Self::new(r.x0.get(), r.y0.get(), r.x1.get(), r.y1.get())
    }

    pub(crate) fn to_rect(self) -> RectPt {
        RectPt::new(Pt::new(self.x0), Pt::new(self.y0), Pt::new(self.x1), Pt::new(self.y1))
    }

    pub(crate) fn finite(&self) -> bool {
        [self.x0, self.y0, self.x1, self.y1].iter().all(|v| v.is_finite())
    }

    pub(crate) fn w(&self) -> f64 {
        self.x1 - self.x0
    }

    pub(crate) fn h(&self) -> f64 {
        self.y1 - self.y0
    }

    pub(crate) fn cx(&self) -> f64 {
        f64::midpoint(self.x0, self.x1)
    }

    pub(crate) fn cy(&self) -> f64 {
        f64::midpoint(self.y0, self.y1)
    }

    pub(crate) fn area(&self) -> f64 {
        self.w() * self.h()
    }

    /// The area both cover.
    pub(crate) fn overlap(&self, other: &Self) -> f64 {
        let w = (self.x1.min(other.x1) - self.x0.max(other.x0)).max(0.0);
        let h = (self.y1.min(other.y1) - self.y0.max(other.y0)).max(0.0);
        w * h
    }

    /// The length both cover along x.
    pub(crate) fn x_overlap(&self, other: &Self) -> f64 {
        (self.x1.min(other.x1) - self.x0.max(other.x0)).max(0.0)
    }

    /// Whether they share at least half of the shorter one's height.
    pub(crate) fn y_overlap_half(&self, other: &Self) -> bool {
        let shared = (self.y1.min(other.y1) - self.y0.max(other.y0)).max(0.0);
        shared >= 0.5 * self.h().min(other.h())
    }

    pub(crate) fn union(&self, other: &Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    /// Whether `other` lies inside this rectangle, give or take [`TOL`].
    pub(crate) fn holds(&self, other: &Self) -> bool {
        self.x0 - TOL <= other.x0 && self.y0 - TOL <= other.y0 && other.x1 <= self.x1 + TOL && other.y1 <= self.y1 + TOL
    }

    /// Intersection over union.
    pub(crate) fn iou(&self, other: &Self) -> f64 {
        let inter = self.overlap(other);
        let union = self.area() + other.area() - inter;
        if union > 0.0 { inter / union } else { 0.0 }
    }
}

/// Whether `a` and `b` are within [`TOL`] of each other.
pub(crate) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

#[cfg(test)]
mod tests {
    use super::R;

    #[test]
    fn iou_of_equal_boxes_is_one_and_of_disjoint_boxes_zero() {
        let a = R::new(0.0, 0.0, 10.0, 10.0);
        assert!((a.iou(&a) - 1.0).abs() < 1e-12);
        assert!(a.iou(&R::new(20.0, 0.0, 30.0, 10.0)).abs() < 1e-12);
    }

    #[test]
    fn new_orders_the_corners() {
        let r = R::new(10.0, 8.0, 2.0, 1.0);
        assert_eq!((r.x0, r.y0, r.x1, r.y1), (2.0, 1.0, 10.0, 8.0));
    }
}
