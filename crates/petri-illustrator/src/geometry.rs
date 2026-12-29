//! Plane geometry for drawing and hit-testing the net. Pure functions, in diagram units.

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::Orientation;

/// Size of a place and a transition on the diagram.
pub(crate) const PLACE_RADIUS: f32 = 18.0;
pub(crate) const TRANSITION_SIZE: Vec2 = Vec2::new(12.0, 40.0);

/// The shape of a node, for clipping arcs at its edge and hit-testing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NodeShape {
    Circle { center: Pos2, radius: f32 },
    Box { center: Pos2, half: Vec2 },
}

impl NodeShape {
    pub(crate) fn place(center: Pos2) -> Self {
        Self::Circle {
            center,
            radius: PLACE_RADIUS,
        }
    }

    /// A standing transition bar.
    #[cfg(test)]
    pub(crate) fn transition(center: Pos2) -> Self {
        Self::transition_with(center, Orientation::Vertical)
    }

    pub(crate) fn transition_with(center: Pos2, orientation: Orientation) -> Self {
        let size = match orientation {
            Orientation::Vertical => TRANSITION_SIZE,
            Orientation::Horizontal => Vec2::new(TRANSITION_SIZE.y, TRANSITION_SIZE.x),
        };
        Self::Box {
            center,
            half: size / 2.0,
        }
    }

    pub(crate) fn center(self) -> Pos2 {
        match self {
            Self::Circle { center, .. } | Self::Box { center, .. } => center,
        }
    }

    /// Half the shape's width measured along `normal` (a unit vector).
    pub(crate) fn half_extent(self, normal: Vec2) -> f32 {
        match self {
            Self::Circle { radius, .. } => radius,
            Self::Box { half, .. } => normal.x.abs() * half.x + normal.y.abs() * half.y,
        }
    }

    /// Whether `p` is inside the shape grown by `tolerance`.
    pub(crate) fn contains(self, p: Pos2, tolerance: f32) -> bool {
        match self {
            Self::Circle { center, radius } => p.distance(center) <= radius + tolerance,
            Self::Box { center, half } => Rect::from_center_size(center, half * 2.0)
                .expand(tolerance)
                .contains(p),
        }
    }

    /// Where the line through `origin` in direction `dir` (a unit vector) leaves the shape going
    /// forward, or `None` if the line misses it.
    pub(crate) fn exit_along(self, origin: Pos2, dir: Vec2) -> Option<Pos2> {
        let t = match self {
            Self::Circle { center, radius } => {
                let f = origin - center;
                let b = f.dot(dir);
                let disc = b * b - (f.length_sq() - radius * radius);
                if disc < 0.0 {
                    return None;
                }
                -b + disc.sqrt()
            }
            Self::Box { center, half } => {
                let (lo, hi) = (center - half, center + half);
                let mut t_min = f32::NEG_INFINITY;
                let mut t_max = f32::INFINITY;
                for (o, d, lo, hi) in [(origin.x, dir.x, lo.x, hi.x), (origin.y, dir.y, lo.y, hi.y)]
                {
                    if d == 0.0 {
                        if o < lo || o > hi {
                            return None;
                        }
                    } else {
                        let (t1, t2) = ((lo - o) / d, (hi - o) / d);
                        t_min = t_min.max(t1.min(t2));
                        t_max = t_max.min(t1.max(t2));
                    }
                }
                if t_min > t_max {
                    return None;
                }
                t_max
            }
        };
        t.is_finite().then(|| origin + dir * t)
    }

    /// The point of its edge nearest to `p`.
    pub(crate) fn edge_at(self, p: Pos2) -> Pos2 {
        match self {
            Self::Circle { .. } => {
                if p == self.center() {
                    return self.boundary_toward(p + Vec2::X);
                }
                self.boundary_toward(p)
            }
            Self::Box { center, half } => {
                let d = p - center;
                let inside = half - d.abs();
                if inside.x <= 0.0 || inside.y <= 0.0 {
                    return center + d.clamp(-half, half);
                }
                // From within, out by the nearest side.
                if inside.x <= inside.y {
                    center + Vec2::new(half.x.copysign(d.x), d.y)
                } else {
                    center + Vec2::new(d.x, half.y.copysign(d.y))
                }
            }
        }
    }

    /// `p`, a point of its edge, at the nearest of points at equal steps along that.
    pub(crate) fn snap_edge(self, p: Pos2) -> Pos2 {
        /// Along a side of a box, from its middle.
        const STEP: f32 = 5.0;
        /// Round a circle: 15°.
        const ANGLE: f32 = std::f32::consts::PI / 12.0;
        let d = p - self.center();
        match self {
            Self::Circle { center, radius } => {
                let angle = (d.angle() / ANGLE).round() * ANGLE;
                center + Vec2::angled(angle) * radius
            }
            Self::Box { center, half } => {
                let round = |v: f32, half: f32| ((v / STEP).round() * STEP).clamp(-half, half);
                let along = if d.x.abs() >= half.x {
                    Vec2::new(d.x, round(d.y, half.y))
                } else {
                    Vec2::new(round(d.x, half.x), d.y)
                };
                center + along
            }
        }
    }

    /// Where a ray from the centre towards `toward` leaves the shape.
    pub(crate) fn boundary_toward(self, toward: Pos2) -> Pos2 {
        let center = self.center();
        let dir = (toward - center).normalized();
        if !dir.x.is_finite() || !dir.y.is_finite() || dir == Vec2::ZERO {
            return center;
        }
        match self {
            Self::Circle { radius, .. } => center + dir * radius,
            Self::Box { half, .. } => {
                let tx = if dir.x == 0.0 {
                    f32::INFINITY
                } else {
                    half.x / dir.x.abs()
                };
                let ty = if dir.y == 0.0 {
                    f32::INFINITY
                } else {
                    half.y / dir.y.abs()
                };
                center + dir * tx.min(ty)
            }
        }
    }
}

/// Distance from `p` to the segment `a`–`b`.
pub(crate) fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 == 0.0 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Distance from `p` to a polyline.
pub(crate) fn distance_to_polyline(p: Pos2, points: &[Pos2]) -> f32 {
    match points {
        [] => f32::INFINITY,
        [only] => p.distance(*only),
        _ => points
            .windows(2)
            .map(|w| distance_to_segment(p, w[0], w[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

/// Whether the segment `a`–`b` crosses or lies inside `rect`.
pub(crate) fn segment_hits_rect(a: Pos2, b: Pos2, rect: Rect) -> bool {
    if rect.contains(a) || rect.contains(b) {
        return true;
    }
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    (0..4).any(|i| segments_cross(a, b, corners[i], corners[(i + 1) % 4]))
}

fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let cross = |o: Pos2, p: Pos2, q: Pos2| (p - o).x * (q - o).y - (p - o).y * (q - o).x;
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// The point halfway along a polyline, and the direction there.
pub(crate) fn middle(points: &[Pos2]) -> Option<(Pos2, Vec2)> {
    let length = |w: &[Pos2]| w[0].distance(w[1]);
    let mut left = points.windows(2).map(length).sum::<f32>() / 2.0;
    for w in points.windows(2) {
        let l = length(w);
        if left <= l && l > 0.0 {
            return Some((w[0].lerp(w[1], left / l), (w[1] - w[0]) / l));
        }
        left -= l;
    }
    None
}

/// Where the segments `a`–`b` and `c`–`d` cross, if they do.
pub(crate) fn crossing(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Option<Pos2> {
    if !segments_cross(a, b, c, d) {
        return None;
    }
    let (r, s) = (b - a, d - c);
    let cross = r.x * s.y - r.y * s.x;
    if cross.abs() < 1e-3 {
        return None;
    }
    let t = ((c - a).x * s.y - (c - a).y * s.x) / cross;
    Some(a + r * t)
}

impl NodeShape {
    /// The smallest box around the shape.
    pub(crate) fn bounds(self) -> Rect {
        match self {
            Self::Circle { center, radius } => {
                Rect::from_center_size(center, Vec2::splat(2.0 * radius))
            }
            Self::Box { center, half } => Rect::from_center_size(center, half * 2.0),
        }
    }

    /// Whether the shape overlaps `rect`.
    pub(crate) fn hits_rect(self, rect: Rect) -> bool {
        match self {
            Self::Circle { center, radius } => {
                let nearest = rect.clamp(center);
                nearest.distance(center) <= radius
            }
            Self::Box { center, half } => {
                Rect::from_center_size(center, half * 2.0).intersects(rect)
            }
        }
    }
}

/// `value` rounded to the nearest multiple of `step`.
pub(crate) fn snap(value: Pos2, step: f32) -> Pos2 {
    Pos2::new(
        (value.x / step).round() * step,
        (value.y / step).round() * step,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_point_of_an_edge() {
        let bar = NodeShape::transition(Pos2::ZERO);
        for (p, edge) in [
            ((-50.0, 7.0), (-6.0, 7.0)),
            ((-2.0, 7.0), (-6.0, 7.0)),
            ((1.0, 18.0), (1.0, 20.0)),
            ((40.0, 90.0), (6.0, 20.0)),
        ] {
            assert_eq!(bar.edge_at(p.into()), edge.into());
        }
        assert_eq!(bar.snap_edge(Pos2::new(-6.0, 7.0)), Pos2::new(-6.0, 5.0));
        assert_eq!(bar.snap_edge(Pos2::new(1.0, 20.0)), Pos2::new(0.0, 20.0));
        let place = NodeShape::place(Pos2::ZERO);
        assert!(close(
            place.edge_at(Pos2::new(0.0, 3.0)),
            Pos2::new(0.0, 18.0)
        ));
        assert!(place.edge_at(Pos2::ZERO).distance(Pos2::ZERO) > 17.0);
        assert!(close(
            place.snap_edge(Pos2::new(18.0, 1.0)),
            Pos2::new(18.0, 0.0)
        ));
    }

    fn close(a: Pos2, b: Pos2) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn circle_boundary_is_at_radius() {
        let shape = NodeShape::place(Pos2::new(10.0, 10.0));
        let p = shape.boundary_toward(Pos2::new(100.0, 10.0));
        assert!(close(p, Pos2::new(10.0 + PLACE_RADIUS, 10.0)));
    }

    #[test]
    fn box_boundary_hits_the_nearest_side() {
        let shape = NodeShape::transition(Pos2::ZERO);
        let right = shape.boundary_toward(Pos2::new(50.0, 0.0));
        assert!(close(right, Pos2::new(TRANSITION_SIZE.x / 2.0, 0.0)));
        let down = shape.boundary_toward(Pos2::new(0.0, 50.0));
        assert!(close(down, Pos2::new(0.0, TRANSITION_SIZE.y / 2.0)));
        // Same point as the centre: stays at the centre instead of producing NaN.
        assert!(close(shape.boundary_toward(Pos2::ZERO), Pos2::ZERO));
    }

    #[test]
    fn horizontal_transition_is_wide() {
        let shape = NodeShape::transition_with(Pos2::ZERO, Orientation::Horizontal);
        let down = shape.boundary_toward(Pos2::new(0.0, 50.0));
        assert!(close(down, Pos2::new(0.0, TRANSITION_SIZE.x / 2.0)));
        assert!(shape.contains(Pos2::new(TRANSITION_SIZE.y / 2.0 - 1.0, 0.0), 0.0));
    }

    #[test]
    fn hit_tests_use_tolerance() {
        let place = NodeShape::place(Pos2::ZERO);
        assert!(place.contains(Pos2::new(PLACE_RADIUS + 1.0, 0.0), 2.0));
        assert!(!place.contains(Pos2::new(PLACE_RADIUS + 3.0, 0.0), 2.0));
    }

    #[test]
    fn segment_distance() {
        let a = Pos2::new(0.0, 0.0);
        let b = Pos2::new(10.0, 0.0);
        assert!((distance_to_segment(Pos2::new(5.0, 3.0), a, b) - 3.0).abs() < 1e-5);
        assert!((distance_to_segment(Pos2::new(-4.0, 3.0), a, b) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn exit_points_along_shifted_lines() {
        let place = NodeShape::place(Pos2::ZERO);
        let right = Vec2::new(1.0, 0.0);
        // Through the centre: at the radius.
        assert!(close(
            place.exit_along(Pos2::ZERO, right).unwrap(),
            Pos2::new(PLACE_RADIUS, 0.0)
        ));
        // Shifted line: still on the circle.
        let p = place.exit_along(Pos2::new(0.0, 7.0), right).unwrap();
        assert!((p.distance(Pos2::ZERO) - PLACE_RADIUS).abs() < 1e-3 && p.x > 0.0);
        // A line that misses.
        assert_eq!(place.exit_along(Pos2::new(0.0, 50.0), right), None);

        let transition = NodeShape::transition(Pos2::ZERO);
        let left = transition.exit_along(Pos2::new(0.0, 7.0), -right).unwrap();
        assert!(close(left, Pos2::new(-TRANSITION_SIZE.x / 2.0, 7.0)));
    }

    #[test]
    fn segments_and_rects() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0));
        // Passes straight through without an end inside.
        assert!(segment_hits_rect(
            Pos2::new(-5.0, 5.0),
            Pos2::new(15.0, 5.0),
            rect
        ));
        assert!(segment_hits_rect(
            Pos2::new(5.0, 5.0),
            Pos2::new(50.0, 50.0),
            rect
        ));
        assert!(!segment_hits_rect(
            Pos2::new(-5.0, 20.0),
            Pos2::new(15.0, 20.0),
            rect
        ));

        assert!(NodeShape::place(Pos2::new(-10.0, 5.0)).hits_rect(rect));
        assert!(!NodeShape::place(Pos2::new(-30.0, 5.0)).hits_rect(rect));
        assert!(NodeShape::transition(Pos2::new(14.0, 5.0)).hits_rect(rect));
    }

    #[test]
    fn snapping() {
        assert_eq!(snap(Pos2::new(14.0, -16.0), 10.0), Pos2::new(10.0, -20.0));
    }
}
