//! Converts SVG elliptical arcs to cubic Bézier curves, so icons and progress
//! rings have one precise implementation on every renderer.
use std::f32::consts::{PI, TAU};

pub type P = (f32, f32);

/// Curves `[control 1, control 2, end]` for the arc from `from` to `to`.
#[allow(clippy::too_many_arguments)]
pub fn svg_arc(from: P, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, to: P) -> Vec<[P; 3]> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return vec![];
    }
    if rx < 1e-6 || ry < 1e-6 {
        return vec![[from, to, to]];
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    // Radii too small to span the end points are scaled up, as SVG requires.
    let l = (x * x) / (rx * rx) + (y * y) / (ry * ry);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let d = rx * rx * y * y + ry * ry * x * x;
    let k = ((rx * rx * ry * ry - d) / d).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let a0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let a1 = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let mut da = a1 - a0;
    if sweep && da < 0.0 {
        da += TAU;
    } else if !sweep && da > 0.0 {
        da -= TAU;
    }
    let (ox, oy) = (c * cx - s * cy + (from.0 + to.0) / 2.0, s * cx + c * cy + (from.1 + to.1) / 2.0);
    let n = (da.abs() / (PI / 2.0) - 1e-3).ceil().max(1.0);
    let step = da / n;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f32, k: f32| {
        let (sa, ca) = a.sin_cos();
        let (px, py) = (rx * (ca - k * sa), ry * (sa + k * ca));
        (c * px - s * py + ox, s * px + c * py + oy)
    };
    (0..n as usize)
        .map(|i| {
            let (a, b) = (a0 + step * i as f32, a0 + step * (i + 1) as f32);
            let end = if i + 1 == n as usize { to } else { at(b, 0.0) };
            [at(a, t), at(b, -t), end]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mid(from: P, b: [P; 3]) -> P {
        let f = |a: f32, b: f32, c: f32, d: f32| (a + 3.0 * b + 3.0 * c + d) / 8.0;
        (f(from.0, b[0].0, b[1].0, b[2].0), f(from.1, b[0].1, b[1].1, b[2].1))
    }

    #[test]
    fn quarter_and_large_arcs_stay_on_the_circle() {
        let q = svg_arc((1.0, 0.0), 1.0, 1.0, 0.0, false, true, (0.0, 1.0));
        assert_eq!(q.len(), 1);
        let m = mid((1.0, 0.0), q[0]);
        assert!((m.0.hypot(m.1) - 1.0).abs() < 1e-3 && m.0 > 0.6 && m.1 > 0.6);
        let l = svg_arc((1.0, 0.0), 1.0, 1.0, 0.0, true, false, (0.0, 1.0));
        assert_eq!(l.len(), 3);
        for c in &l {
            assert!((c[2].0.hypot(c[2].1) - 1.0).abs() < 1e-3);
        }
        assert!(l[0][2].1 < -0.9);
    }

    #[test]
    fn degenerate_input_is_safe() {
        assert!(svg_arc((1.0, 1.0), 2.0, 2.0, 0.0, false, true, (1.0, 1.0)).is_empty());
        assert_eq!(svg_arc((0.0, 0.0), 0.0, 2.0, 0.0, false, true, (4.0, 0.0)).len(), 1);
        for b in svg_arc((0.0, 0.0), 1.0, 1.0, 30.0, false, true, (10.0, 0.0)) {
            assert!(b.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        }
    }
}
