//! A drag includes the pixels under both ends of the pointer.
//! Internally each screen axis is half-open. The extra bit of range lets a
//! selection include the last i32 coordinate without wrapping its stop value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct P {
    pub x: i32,
    pub y: i32,
}

pub const fn p(x: i32, y: i32) -> P {
    P { x, y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub const fn r(x: i32, y: i32, w: i32, h: i32) -> R {
    R { x, y, w, h }
}

#[derive(Clone, Copy)]
struct Span {
    start: i64,
    stop: i64,
}

fn coordinate(n: i64) -> i32 {
    n.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

#[derive(Clone, Copy)]
enum Side {
    First,
    Center,
    Last,
}

use Side::*;
const GRIPS: [(Side, Side); 8] = [
    (First, First),
    (Center, First),
    (Last, First),
    (Last, Center),
    (Last, Last),
    (Center, Last),
    (First, Last),
    (First, Center),
];

impl Span {
    fn pixels(origin: i32, count: i32) -> Self {
        let start = i64::from(origin);
        Self {
            start,
            stop: start + i64::from(count.max(0)),
        }
    }

    fn drag(from: i32, to: i32) -> Self {
        let (left, right) = if from <= to { (from, to) } else { (to, from) };
        Self {
            start: left.into(),
            stop: i64::from(right) + 1,
        }
    }

    fn length(self) -> i32 {
        coordinate((self.stop - self.start).max(0))
    }

    fn spot(self, side: Side) -> i32 {
        coordinate(match side {
            First => self.start,
            Center => self.start + (self.stop - self.start) / 2,
            Last => (self.stop - 1).max(self.start),
        })
    }

    fn reshape(self, grip: Side, pointer: i32) -> Self {
        match grip {
            Center => self,
            First => Self::drag(self.spot(Last), pointer),
            Last => Self::drag(self.spot(First), pointer),
        }
    }

    fn restrict(self, n: i32) -> i32 {
        n.clamp(self.spot(First), self.spot(Last))
    }

    fn crop(self, bounds: Self) -> Self {
        let start = self.start.max(bounds.start);
        let limit = self.stop.min(bounds.stop);
        Self {
            start,
            stop: limit.max(start),
        }
    }

    fn place(self, bounds: Self) -> Self {
        let extent = (self.stop - self.start).min(bounds.stop - bounds.start);
        let start = self.start.clamp(bounds.start, bounds.stop - extent);
        Self {
            start,
            stop: start + extent,
        }
    }

    fn pad(self, n: i32) -> Self {
        let n = i64::from(n).max(-((self.stop - self.start + 1) / 2));
        let start = self.start - n;
        Self {
            start,
            stop: (self.stop + n).max(start),
        }
    }

    fn includes(self, n: i32) -> bool {
        (self.start..self.stop).contains(&i64::from(n))
    }
}

impl P {
    pub fn by(self, dx: i32, dy: i32) -> P {
        p(self.x.saturating_add(dx), self.y.saturating_add(dy))
    }
    pub fn within(self, b: R) -> P {
        p(b.columns().restrict(self.x), b.rows().restrict(self.y))
    }
    pub fn far(self, other: P) -> bool {
        self.x.abs_diff(other.x) >= 3 || self.y.abs_diff(other.y) >= 3
    }
    // When several grips share a hit box, choose the closest center.
    // A tie goes to the first one in the caller's drawing order.
    pub fn nearest(self, points: impl IntoIterator<Item = P>, radius: i32) -> Option<usize> {
        let limit = u32::try_from(radius).ok()?;
        points
            .into_iter()
            .enumerate()
            .filter_map(|(index, pos)| {
                let x = self.x.abs_diff(pos.x);
                let y = self.y.abs_diff(pos.y);
                if x > limit || y > limit {
                    return None;
                }
                Some((u64::from(x).pow(2) + u64::from(y).pow(2), index))
            })
            .min()
            .map(|(_, index)| index)
    }

    pub fn touches_segment(self, start: P, end: P, radius: i32) -> bool {
        // Project the pointer onto the finite shaft, including short arrows.
        let offset = |v: P| {
            (
                f64::from(v.x) - f64::from(start.x),
                f64::from(v.y) - f64::from(start.y),
            )
        };
        let (u, v) = offset(end);
        let (x, y) = offset(self);
        let norm = u * u + v * v;
        let t = if norm == 0. {
            0.
        } else {
            ((x * u + y * v) / norm).clamp(0., 1.)
        };
        (x - t * u).hypot(y - t * v) <= f64::from(radius)
    }
}

impl R {
    fn columns(self) -> Span {
        Span::pixels(self.x, self.w)
    }
    fn rows(self) -> Span {
        Span::pixels(self.y, self.h)
    }
    fn combine(cols: Span, rows: Span) -> Self {
        r(
            cols.spot(First),
            rows.spot(First),
            cols.length(),
            rows.length(),
        )
    }
    pub fn between(start: P, cursor: P) -> Self {
        Self::combine(Span::drag(start.x, cursor.x), Span::drag(start.y, cursor.y))
    }
    pub fn right(self) -> i32 {
        coordinate(self.columns().stop)
    }
    pub fn bottom(self) -> i32 {
        coordinate(self.rows().stop)
    }
    pub fn mid(self) -> P {
        p(self.columns().spot(Center), self.rows().spot(Center))
    }
    pub fn contains(self, point: P) -> bool {
        self.columns().includes(point.x) && self.rows().includes(point.y)
    }
    pub fn by(self, dx: i32, dy: i32) -> Self {
        let start = p(self.x, self.y).by(dx, dy);
        r(start.x, start.y, self.w, self.h)
    }
    pub fn grow(self, margin: i32) -> Self {
        Self::combine(self.columns().pad(margin), self.rows().pad(margin))
    }
    pub fn fit(self, area: R) -> Self {
        Self::combine(
            self.columns().place(area.columns()),
            self.rows().place(area.rows()),
        )
    }
    pub fn clip(self, area: R) -> Self {
        Self::combine(
            self.columns().crop(area.columns()),
            self.rows().crop(area.rows()),
        )
    }
    pub fn handles(self) -> [P; 8] {
        GRIPS.map(|(x, y)| p(self.columns().spot(x), self.rows().spot(y)))
    }
    pub fn handle_at(self, cursor: P) -> Option<usize> {
        cursor.nearest(self.handles(), 5)
    }
    pub fn resize(self, i: usize, cursor: P) -> Self {
        let Some(&(horizontal, vertical)) = GRIPS.get(i) else {
            return self;
        };
        Self::combine(
            self.columns().reshape(horizontal, cursor.x),
            self.rows().reshape(vertical, cursor.y),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_drag_and_min_size() {
        assert_eq!(R::between(p(33, 19), p(-4, 1)), r(-4, 1, 38, 19));
        assert_eq!(R::between(p(2, 2), p(2, 2)).w, 1)
    }
    #[test]
    fn all_handles() {
        let b = r(40, 50, 123, 456);
        for (i, pt) in b.handles().iter().enumerate() {
            assert_eq!(b.resize(i, *pt), b);
            assert_eq!(b.handle_at(*pt), Some(i))
        }
        assert_eq!(b.resize(7, p(30, 20)), r(30, 50, 133, 456))
    }
    #[test]
    fn negative_monitor() {
        assert_eq!(r(-2000, 0, 220, 300).fit(r(-1920, 0, 3840, 1080)).x, -1920);
    }

    #[test]
    fn drag_coverage_includes_both_endpoints_in_all_directions() {
        for start_x in -3..=3 {
            for start_y in -3..=3 {
                for end_x in -3..=3 {
                    for end_y in -3..=3 {
                        let a = p(start_x, start_y);
                        let b = p(end_x, end_y);
                        let rect = R::between(a, b);
                        assert_eq!(rect, R::between(b, a));
                        assert!(rect.contains(a) && rect.contains(b));
                        assert_eq!(rect.w as u32, a.x.abs_diff(b.x) + 1);
                        assert_eq!(rect.h as u32, a.y.abs_diff(b.y) + 1);
                        assert!(!rect.contains(p(rect.right(), rect.y)));
                        assert!(!rect.contains(p(rect.x, rect.bottom())));
                    }
                }
            }
        }
    }

    #[test]
    fn cropping_matches_a_pixel_by_pixel_mask() {
        let view = r(-2, -1, 5, 4);
        for x in -4..=4 {
            for y in -4..=4 {
                for size in 0..=6 {
                    let box_ = r(x, y, size, 6 - size);
                    let visible = box_.clip(view);
                    assert_eq!(visible, view.clip(box_));
                    for yy in -5..=5 {
                        for xx in -5..=5 {
                            let test = p(xx, yy);
                            assert_eq!(
                                visible.contains(test),
                                view.contains(test) && box_.contains(test)
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(r(0, 0, 12, 12).clip(r(12, 6, 3, 2)), r(12, 6, 0, 2));
    }

    #[test]
    fn tiny_selection_hits_the_nearest_grip_and_can_flip() {
        let small = r(-4, 10, 5, 5);
        for (i, at) in small.handles().into_iter().enumerate() {
            assert_eq!(small.handle_at(at), Some(i));
            assert_eq!(small.resize(i, at), small);
        }
        assert_eq!(small.resize(7, p(6, 900)), r(0, 10, 7, 5));
        assert_eq!(small.resize(1, p(900, 19)), r(-4, 14, 5, 6));
        assert_eq!(small.resize(0, p(1, 15)), r(0, 14, 2, 2));
        assert_eq!(small.resize(8, p(1, 15)), small);
        assert_eq!(small.handle_at(p(6, 10)), None);
    }

    #[test]
    fn empty_and_extreme_bounds_do_not_wrap() {
        let zero = r(-9, 7, 0, 0);
        assert_eq!(p(100, 100).within(zero), p(-9, 7));
        assert_eq!(r(50, 50, 100, 100).fit(zero), zero);
        let point = p(i32::MAX, i32::MIN);
        let one = R::between(point, point);
        assert!(one.contains(point));
        assert_eq!(one.mid(), point);
        assert_eq!(one.handles(), [point; 8]);
        assert!(point.far(p(i32::MIN, i32::MAX)));
        assert!(!one.grow(-30).contains(point));
        assert_eq!(one.handle_at(p(i32::MIN, i32::MAX)), None);
    }
    #[test]
    fn short_and_diagonal_arrows_have_finite_hit_zones() {
        let start = p(-6, -6);
        let end = p(10, 10);
        assert!(p(3, 4).touches_segment(start, end, 1));
        assert!(!p(15, 15).touches_segment(start, end, 3));
        assert!(!p(8, 0).touches_segment(start, end, 4));
        assert!(p(10, 10).touches_segment(end, end, 0));
        assert!(!p(11, 10).touches_segment(end, end, 0));
        assert_eq!(p(1, 0).nearest([p(0, 0), p(1, 0)], 8), Some(1));
    }
}
