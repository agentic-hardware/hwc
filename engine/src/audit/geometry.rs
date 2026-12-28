//! Exact plane geometry for copper clearance: segments and rotated rounded rectangles.
//!
//! KiCad's Y axis points down and positive angles turn counter-clockwise on screen, so a local
//! point `(x, y)` maps to `(x cos a + y sin a, -x sin a + y cos a)`.

pub type Point = (f64, f64);

/// Chords used for one track arc.
pub const ARC_CHORDS: usize = 16;

pub fn rotate((x, y): Point, angle_rad: f64) -> Point {
    let (s, c) = angle_rad.sin_cos();
    (x * c + y * s, -x * s + y * c)
}

/// A rectangle of half size `(hx, hy)`, rotated, and grown by a corner radius `r`.
/// A circle has `hx == hy == 0`; an oval has one zero half size; a plain rectangle has `r == 0`.
#[derive(Debug, Clone, Copy)]
pub struct RoundRect {
    pub center: Point,
    pub hx: f64,
    pub hy: f64,
    pub r: f64,
    pub angle_rad: f64,
}

impl RoundRect {
    pub fn circle(center: Point, radius: f64) -> Self {
        Self {
            center,
            hx: 0.0,
            hy: 0.0,
            r: radius,
            angle_rad: 0.0,
        }
    }

    /// Full-size `(sx, sy)` shape whose corners are rounded by `r`.
    pub fn sized(center: Point, (sx, sy): Point, r: f64, angle_rad: f64) -> Self {
        let r = r.clamp(0.0, sx.min(sy) / 2.0);
        Self {
            center,
            hx: sx / 2.0 - r,
            hy: sy / 2.0 - r,
            r,
            angle_rad,
        }
    }

    fn to_local(self, p: Point) -> Point {
        rotate((p.0 - self.center.0, p.1 - self.center.1), -self.angle_rad)
    }

    fn corners(&self) -> [Point; 4] {
        [
            (-self.hx, -self.hy),
            (self.hx, -self.hy),
            (self.hx, self.hy),
            (-self.hx, self.hy),
        ]
        .map(|p| {
            let (x, y) = rotate(p, self.angle_rad);
            (self.center.0 + x, self.center.1 + y)
        })
    }

    /// Distance from the edge to a point; zero or less when the point is inside.
    pub fn to_point(&self, p: Point) -> f64 {
        let (x, y) = self.to_local(p);
        let dx = (x.abs() - self.hx).max(0.0);
        let dy = (y.abs() - self.hy).max(0.0);
        dx.hypot(dy) - self.r
    }

    pub fn to_segment(&self, a: Point, b: Point) -> f64 {
        let c = self.corners();
        let mut best = self.to_point(a).min(self.to_point(b)) + self.r;
        for i in 0..4 {
            best = best.min(segment_distance(a, b, c[i], c[(i + 1) % 4]));
        }
        best - self.r
    }

    pub fn to_rect(&self, other: &Self) -> f64 {
        let c = other.corners();
        let mut best = self.to_point(other.center) + self.r;
        if best > 0.0 {
            best = other.to_point(self.center) + other.r;
        }
        for i in 0..4 {
            best = best.min(self.to_segment(c[i], c[(i + 1) % 4]) + self.r);
        }
        best - self.r - other.r
    }
}

pub fn point_segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= 1e-18 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Distance between two segments; zero when they cross.
pub fn segment_distance(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let cross =
        |o: Point, p: Point, q: Point| (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0);
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

/// Points along the arc through `start`, `mid`, and `end`: 16 chords on the exact circumcircle.
pub fn arc_points(start: Point, mid: Point, end: Point) -> Vec<Point> {
    let ((sx, sy), (mx, my), (ex, ey)) = (start, mid, end);
    let d = 2.0 * (sx * (my - ey) + mx * (ey - sy) + ex * (sy - my));
    if d.abs() < 1e-9 {
        return vec![start, mid, end];
    }
    let (s2, m2, e2) = (sx * sx + sy * sy, mx * mx + my * my, ex * ex + ey * ey);
    let cx = (s2 * (my - ey) + m2 * (ey - sy) + e2 * (sy - my)) / d;
    let cy = (s2 * (ex - mx) + m2 * (sx - ex) + e2 * (mx - sx)) / d;
    let r = (sx - cx).hypot(sy - cy);
    let a0 = (sy - cy).atan2(sx - cx);
    let tau = std::f64::consts::TAU;
    let span = ((ey - cy).atan2(ex - cx) - a0).rem_euclid(tau);
    let to_mid = ((my - cy).atan2(mx - cx) - a0).rem_euclid(tau);
    let sweep = if to_mid <= span { span } else { span - tau };
    (0..=ARC_CHORDS)
        .map(|k| match k {
            0 => start,
            ARC_CHORDS => end,
            _ => {
                let a = a0 + sweep * k as f64 / ARC_CHORDS as f64;
                (cx + r * a.cos(), cy + r * a.sin())
            }
        })
        .collect()
}

/// Axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut it = points.into_iter();
        let (x, y) = it.next()?;
        let first = Self {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        };
        Some(it.fold(first, |b, (x, y)| Self {
            x0: b.x0.min(x),
            y0: b.y0.min(y),
            x1: b.x1.max(x),
            y1: b.y1.max(y),
        }))
    }

    /// Whether the interiors overlap. Boxes that only touch do not.
    pub fn overlaps(&self, o: &Self) -> bool {
        const EPS: f64 = 1e-6;
        self.x0 < o.x1 - EPS && o.x0 < self.x1 - EPS && self.y0 < o.y1 - EPS && o.y0 < self.y1 - EPS
    }

    pub fn inside(&self, o: &Self) -> bool {
        const EPS: f64 = 1e-6;
        self.x0 >= o.x0 - EPS
            && self.y0 >= o.y0 - EPS
            && self.x1 <= o.x1 + EPS
            && self.y1 <= o.y1 + EPS
    }
}
