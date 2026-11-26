use glam::{Affine2, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl Aabb {
    pub fn from_points(pts: &[Vec2]) -> Self {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for p in pts {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        if !min_x.is_finite() {
            return Self {
                min_x: 0.0,
                min_y: 0.0,
                max_x: 0.0,
                max_y: 0.0,
            };
        }
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    pub fn expand(self, pad: f32) -> Self {
        Self {
            min_x: self.min_x - pad,
            min_y: self.min_y - pad,
            max_x: self.max_x + pad,
            max_y: self.max_y + pad,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    pub fn intersect(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.max(other.min_x),
            min_y: self.min_y.max(other.min_y),
            max_x: self.max_x.min(other.max_x),
            max_y: self.max_y.min(other.max_y),
        }
    }

    pub fn transformed(self, t: &Transform2D) -> Self {
        let corners = [
            t.apply_point(Vec2::new(self.min_x, self.min_y)),
            t.apply_point(Vec2::new(self.max_x, self.min_y)),
            t.apply_point(Vec2::new(self.max_x, self.max_y)),
            t.apply_point(Vec2::new(self.min_x, self.max_y)),
        ];
        Self::from_points(&corners)
    }

    pub fn transformed_affine(self, m: &Affine2) -> Self {
        let corners = [
            m.transform_point2(Vec2::new(self.min_x, self.min_y)),
            m.transform_point2(Vec2::new(self.max_x, self.min_y)),
            m.transform_point2(Vec2::new(self.max_x, self.max_y)),
            m.transform_point2(Vec2::new(self.min_x, self.max_y)),
        ];
        Self::from_points(&corners)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    #[serde(default)]
    pub translate: [f32; 2],
    #[serde(default)]
    pub rotate_deg: f32,
    #[serde(default = "default_scale")]
    pub scale: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            translate: [0.0, 0.0],
            rotate_deg: 0.0,
            scale: [1.0, 1.0],
            pivot: None,
        }
    }
}

impl Transform2D {
    pub fn apply_point(&self, p: Vec2) -> Vec2 {
        let piv = self.pivot.map(Vec2::from_array).unwrap_or(Vec2::ZERO);
        let sx = if self.scale[0].abs() < 1e-4 {
            1.0
        } else {
            self.scale[0]
        };
        let sy = if self.scale[1].abs() < 1e-4 {
            1.0
        } else {
            self.scale[1]
        };
        let rel = p - piv;
        let scaled = Vec2::new(rel.x * sx, rel.y * sy);
        let rad = self.rotate_deg.to_radians();
        let (s, c) = rad.sin_cos();
        let rot = Vec2::new(scaled.x * c - scaled.y * s, scaled.x * s + scaled.y * c);
        rot + piv + Vec2::from_array(self.translate)
    }

    pub fn inverse_point(&self, p: Vec2) -> (Vec2, f32) {
        let piv = self.pivot.map(Vec2::from_array).unwrap_or(Vec2::ZERO);
        let sx = if self.scale[0].abs() < 1e-4 {
            1.0
        } else {
            self.scale[0]
        };
        let sy = if self.scale[1].abs() < 1e-4 {
            1.0
        } else {
            self.scale[1]
        };
        let shifted = p - Vec2::from_array(self.translate) - piv;
        let rad = (-self.rotate_deg).to_radians();
        let (s, c) = rad.sin_cos();
        let unrot = Vec2::new(shifted.x * c - shifted.y * s, shifted.x * s + shifted.y * c);
        let local = Vec2::new(unrot.x / sx, unrot.y / sy) + piv;
        let scale_factor = sx.abs().min(sy.abs()).max(1e-4);
        (local, scale_factor)
    }

    pub fn to_affine(&self, fallback_pivot: Option<[f32; 2]>) -> Affine2 {
        let piv = Vec2::from_array(self.pivot.or(fallback_pivot).unwrap_or([0.0, 0.0]));
        let sx = if self.scale[0].abs() < 1e-4 {
            1.0
        } else {
            self.scale[0]
        };
        let sy = if self.scale[1].abs() < 1e-4 {
            1.0
        } else {
            self.scale[1]
        };
        Affine2::from_translation(piv + Vec2::from_array(self.translate))
            * Affine2::from_angle(self.rotate_deg.to_radians())
            * Affine2::from_scale(Vec2::new(sx, sy))
            * Affine2::from_translation(-piv)
    }

    pub fn affine_scale_factor(m: &Affine2) -> f32 {
        m.matrix2
            .x_axis
            .length()
            .min(m.matrix2.y_axis.length())
            .max(1e-4)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CornerRadii {
    Uniform(f32),
    Four([f32; 4]),
}

impl Default for CornerRadii {
    fn default() -> Self {
        Self::Uniform(0.0)
    }
}

impl CornerRadii {
    pub fn as_array(self) -> [f32; 4] {
        match self {
            Self::Uniform(r) => [r, r, r, r],
            Self::Four(a) => a,
        }
    }

    pub fn max_r(self) -> f32 {
        match self {
            Self::Uniform(r) => r.max(0.0),
            Self::Four(a) => a.iter().copied().fold(0.0_f32, f32::max),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum SdfNode {
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
    },
    RoundedBox {
        cx: f32,
        cy: f32,
        hw: f32,
        hh: f32,
        #[serde(default)]
        r: CornerRadii,
    },
    Capsule {
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        ra: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rb: Option<f32>,
    },
    Polygon {
        points: Vec<[f32; 2]>,
        #[serde(default)]
        round: f32,
    },
    Bezier {
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        p3: Option<[f32; 2]>,
        r0: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        r1: Option<f32>,
    },
    Star {
        cx: f32,
        cy: f32,
        r_outer: f32,
        r_inner: f32,
        #[serde(default = "default_star_points")]
        points: u32,
        #[serde(default)]
        round: f32,
    },
    Ring {
        cx: f32,
        cy: f32,
        r: f32,
        thickness: f32,
    },
    Arc {
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        end_deg: f32,
        thickness: f32,
    },
    Union {
        children: Vec<SdfShape>,
    },
    SmoothUnion {
        #[serde(default = "default_smooth_k")]
        k: f32,
        children: Vec<SdfShape>,
    },
    Subtract {
        base: Box<SdfShape>,
        cut: Box<SdfShape>,
    },
    SmoothSubtract {
        #[serde(default = "default_smooth_k")]
        k: f32,
        base: Box<SdfShape>,
        cut: Box<SdfShape>,
    },
    Intersect {
        children: Vec<SdfShape>,
    },
    SmoothIntersect {
        #[serde(default = "default_smooth_k")]
        k: f32,
        children: Vec<SdfShape>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SdfShape {
    #[serde(flatten)]
    pub node: SdfNode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform2D>,
}

impl SdfShape {
    pub fn from_node(node: SdfNode) -> Self {
        Self {
            node,
            transform: None,
        }
    }

    pub fn eval(&self, p: Vec2) -> f32 {
        if let Some(t) = &self.transform {
            let (local_p, scale_factor) = t.inverse_point(p);
            self.eval_node(local_p) * scale_factor
        } else {
            self.eval_node(p)
        }
    }

    pub fn eval_with_extra_transform(&self, p: Vec2, extra: Option<&Transform2D>) -> f32 {
        if let Some(et) = extra {
            let (p1, sf1) = et.inverse_point(p);
            self.eval(p1) * sf1
        } else {
            self.eval(p)
        }
    }

    pub fn eval_with_affine(&self, p: Vec2, inv_world: Option<&Affine2>, scale_factor: f32) -> f32 {
        if let Some(inv) = inv_world {
            self.eval(inv.transform_point2(p)) * scale_factor
        } else {
            self.eval(p)
        }
    }

    pub fn aabb(&self) -> Aabb {
        let base = self.node_aabb();
        if let Some(t) = &self.transform {
            base.transformed(t)
        } else {
            base
        }
    }

    fn eval_node(&self, p: Vec2) -> f32 {
        match &self.node {
            SdfNode::Circle { cx, cy, r } => (p - Vec2::new(*cx, *cy)).length() - r.max(0.0),
            SdfNode::Ellipse { cx, cy, rx, ry } => {
                sd_ellipse(p - Vec2::new(*cx, *cy), Vec2::new(rx.abs().max(0.5), ry.abs().max(0.5)))
            }
            SdfNode::RoundedBox { cx, cy, hw, hh, r } => {
                sd_rounded_box(p - Vec2::new(*cx, *cy), Vec2::new(hw.abs(), hh.abs()), r.as_array())
            }
            SdfNode::Capsule {
                ax,
                ay,
                bx,
                by,
                ra,
                rb,
            } => sd_uneven_capsule(
                p,
                Vec2::new(*ax, *ay),
                Vec2::new(*bx, *by),
                ra.max(0.1),
                rb.unwrap_or(*ra).max(0.1),
            ),
            SdfNode::Polygon { points, round } => {
                sd_polygon(p, points) - round.max(0.0)
            }
            SdfNode::Bezier {
                p0,
                p1,
                p2,
                p3,
                r0,
                r1,
            } => sd_bezier(
                p,
                Vec2::from_array(*p0),
                Vec2::from_array(*p1),
                Vec2::from_array(*p2),
                p3.map(Vec2::from_array),
                r0.max(0.1),
                r1.unwrap_or(*r0).max(0.1),
            ),
            SdfNode::Star {
                cx,
                cy,
                r_outer,
                r_inner,
                points,
                round,
            } => {
                let pts = star_polygon_points(*cx, *cy, *r_outer, *r_inner, *points);
                sd_polygon(p, &pts) - round.max(0.0)
            }
            SdfNode::Ring {
                cx,
                cy,
                r,
                thickness,
            } => ((p - Vec2::new(*cx, *cy)).length() - r.abs()).abs() - thickness.abs() * 0.5,
            SdfNode::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                thickness,
            } => sd_arc(p - Vec2::new(*cx, *cy), r.abs(), *start_deg, *end_deg, thickness.abs() * 0.5),
            SdfNode::Union { children } => {
                let mut d = f32::INFINITY;
                for c in children {
                    d = d.min(c.eval(p));
                }
                d
            }
            SdfNode::SmoothUnion { k, children } => {
                let mut d = f32::INFINITY;
                let sk = k.max(0.01);
                for c in children {
                    let dc = c.eval(p);
                    if !d.is_finite() {
                        d = dc;
                    } else {
                        d = smin(d, dc, sk);
                    }
                }
                d
            }
            SdfNode::Subtract { base, cut } => base.eval(p).max(-cut.eval(p)),
            SdfNode::SmoothSubtract { k, base, cut } => {
                smax(base.eval(p), -cut.eval(p), k.max(0.01))
            }
            SdfNode::Intersect { children } => {
                let mut d = f32::NEG_INFINITY;
                for c in children {
                    d = d.max(c.eval(p));
                }
                if d.is_finite() { d } else { 1e5 }
            }
            SdfNode::SmoothIntersect { k, children } => {
                let mut d = f32::NEG_INFINITY;
                let sk = k.max(0.01);
                for c in children {
                    let dc = c.eval(p);
                    if !d.is_finite() {
                        d = dc;
                    } else {
                        d = smax(d, dc, sk);
                    }
                }
                if d.is_finite() { d } else { 1e5 }
            }
        }
    }

    fn node_aabb(&self) -> Aabb {
        match &self.node {
            SdfNode::Circle { cx, cy, r } => Aabb {
                min_x: cx - r.abs(),
                min_y: cy - r.abs(),
                max_x: cx + r.abs(),
                max_y: cy + r.abs(),
            },
            SdfNode::Ellipse { cx, cy, rx, ry } => Aabb {
                min_x: cx - rx.abs(),
                min_y: cy - ry.abs(),
                max_x: cx + rx.abs(),
                max_y: cy + ry.abs(),
            },
            SdfNode::RoundedBox { cx, cy, hw, hh, r } => {
                let _ = r;
                Aabb {
                    min_x: cx - hw.abs(),
                    min_y: cy - hh.abs(),
                    max_x: cx + hw.abs(),
                    max_y: cy + hh.abs(),
                }
            }
            SdfNode::Capsule {
                ax,
                ay,
                bx,
                by,
                ra,
                rb,
            } => {
                let pad = ra.abs().max(rb.unwrap_or(*ra).abs());
                Aabb {
                    min_x: ax.min(*bx) - pad,
                    min_y: ay.min(*by) - pad,
                    max_x: ax.max(*bx) + pad,
                    max_y: ay.max(*by) + pad,
                }
            }
            SdfNode::Polygon { points, round } => {
                let pts: Vec<Vec2> = points.iter().map(|p| Vec2::from_array(*p)).collect();
                Aabb::from_points(&pts).expand(round.abs())
            }
            SdfNode::Bezier {
                p0,
                p1,
                p2,
                p3,
                r0,
                r1,
            } => {
                let mut pts = vec![Vec2::from_array(*p0), Vec2::from_array(*p1), Vec2::from_array(*p2)];
                if let Some(q3) = p3 {
                    pts.push(Vec2::from_array(*q3));
                }
                let pad = r0.abs().max(r1.unwrap_or(*r0).abs());
                Aabb::from_points(&pts).expand(pad)
            }
            SdfNode::Star {
                cx,
                cy,
                r_outer,
                r_inner,
                round,
                ..
            } => {
                let r = r_outer.abs().max(r_inner.abs()) + round.abs();
                Aabb {
                    min_x: cx - r,
                    min_y: cy - r,
                    max_x: cx + r,
                    max_y: cy + r,
                }
            }
            SdfNode::Ring {
                cx,
                cy,
                r,
                thickness,
            }
            | SdfNode::Arc {
                cx,
                cy,
                r,
                thickness,
                ..
            } => {
                let pad = r.abs() + thickness.abs() * 0.5;
                Aabb {
                    min_x: cx - pad,
                    min_y: cy - pad,
                    max_x: cx + pad,
                    max_y: cy + pad,
                }
            }
            SdfNode::Union { children } => union_aabbs(children, 0.0),
            SdfNode::SmoothUnion { k, children } => union_aabbs(children, k.abs()),
            SdfNode::Subtract { base, .. } => base.aabb(),
            SdfNode::SmoothSubtract { k, base, .. } => base.aabb().expand(k.abs()),
            SdfNode::Intersect { children } | SdfNode::SmoothIntersect { children, .. } => {
                let mut acc: Option<Aabb> = None;
                for c in children {
                    let b = c.aabb();
                    acc = Some(match acc {
                        None => b,
                        Some(a) => a.intersect(b),
                    });
                }
                acc.unwrap_or(Aabb {
                    min_x: 0.0,
                    min_y: 0.0,
                    max_x: 0.0,
                    max_y: 0.0,
                })
            }
        }
    }
}

fn union_aabbs(children: &[SdfShape], pad: f32) -> Aabb {
    let mut acc: Option<Aabb> = None;
    for c in children {
        let b = c.aabb();
        acc = Some(match acc {
            None => b,
            Some(a) => a.union(b),
        });
    }
    acc.unwrap_or(Aabb {
        min_x: 0.0,
        min_y: 0.0,
        max_x: 0.0,
        max_y: 0.0,
    })
    .expand(pad)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

fn sd_rounded_box(p: Vec2, b: Vec2, r: [f32; 4]) -> f32 {
    let rx = if p.x > 0.0 {
        if p.y > 0.0 { r[2] } else { r[1] }
    } else if p.y > 0.0 {
        r[3]
    } else {
        r[0]
    };
    let radius = rx.clamp(0.0, b.x.min(b.y));
    let q = p.abs() - b + Vec2::splat(radius);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius
}

fn sd_ellipse(p: Vec2, ab: Vec2) -> f32 {
    if (ab.x - ab.y).abs() < 1e-3 {
        return p.length() - ab.x;
    }
    let mut pa = p.abs();
    let mut e = ab;
    if pa.x > pa.y {
        std::mem::swap(&mut pa.x, &mut pa.y);
        std::mem::swap(&mut e.x, &mut e.y);
    }
    let l = e.y * e.y - e.x * e.x;
    let m = e.x * pa.x / l;
    let m2 = m * m;
    let n = e.y * pa.y / l;
    let n2 = n * n;
    let c = (m2 + n2 - 1.0) / 3.0;
    let c3 = c * c * c;
    let q = c3 + m2 * n2 * 2.0;
    let d = c3 + m2 * n2;
    let g = m + m * n2;
    let co = if d < 0.0 {
        let h = (q / c3).clamp(-1.0, 1.0).acos() / 3.0;
        let s = h.cos();
        let t = h.sin() * 3.0_f32.sqrt();
        let rx = (-c * (s + t + 2.0) + m2).max(0.0).sqrt();
        let ry = (-c * (s - t + 2.0) + m2).max(0.0).sqrt();
        (ry + l.signum() * rx + g.abs() / (rx * ry) - m) * 0.5
    } else {
        let h = 2.0 * m * n * d.sqrt();
        let s = (q + h).signum() * (q + h).abs().powf(1.0 / 3.0);
        let u = (q - h).signum() * (q - h).abs().powf(1.0 / 3.0);
        let rx = -s - u - c * 4.0 + 2.0 * m2;
        let ry = (s - u) * 3.0_f32.sqrt();
        let rm = (rx * rx + ry * ry).sqrt();
        (ry / (rm - rx).max(1e-6).sqrt() + 2.0 * g / rm.max(1e-6) - m) * 0.5
    };
    let r = e * Vec2::new(co, (1.0 - co * co).max(0.0).sqrt());
    (r - pa).length() * (pa.y - r.y).signum()
}

fn sd_uneven_capsule(p: Vec2, a: Vec2, b: Vec2, r1: f32, r2: f32) -> f32 {
    let ab = b - a;
    let l = ab.length();
    if l < 1e-4 {
        return (p - a).length() - r1.max(r2);
    }
    let dir = ab / l;
    let norm = Vec2::new(-dir.y, dir.x);
    let q = Vec2::new((p - a).dot(norm).abs(), (p - a).dot(dir));
    let b_val = (r1 - r2) / l;
    let a_val = (1.0 - b_val * b_val).max(0.0).sqrt();
    let k = q.dot(Vec2::new(-b_val, a_val));
    if k < 0.0 {
        return q.length() - r1;
    }
    if k > a_val * l {
        return (q - Vec2::new(0.0, l)).length() - r2;
    }
    q.dot(Vec2::new(a_val, b_val)) - r1
}

fn sd_polygon(p: Vec2, pts: &[[f32; 2]]) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1e5;
    }
    let first = Vec2::from_array(pts[0]);
    let mut d = (p - first).length_squared();
    let mut s = 1.0_f32;
    for i in 0..n {
        let j = if i == 0 { n - 1 } else { i - 1 };
        let vi = Vec2::from_array(pts[i]);
        let vj = Vec2::from_array(pts[j]);
        let e = vj - vi;
        let w = p - vi;
        let e_len2 = e.dot(e);
        let t = if e_len2 > 1e-8 {
            (w.dot(e) / e_len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let b = w - e * t;
        d = d.min(b.dot(b));
        let c0 = p.y >= vi.y;
        let c1 = p.y < vj.y;
        let c2 = e.x * w.y > e.y * w.x;
        if (c0 && c1 && c2) || (!c0 && !c1 && !c2) {
            s = -s;
        }
    }
    s * d.sqrt()
}

fn sd_bezier(
    p: Vec2,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    p3: Option<Vec2>,
    r0: f32,
    r1: f32,
) -> f32 {
    let eval = |t: f32| -> Vec2 {
        let u = 1.0 - t;
        if let Some(q3) = p3 {
            p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + q3 * (t * t * t)
        } else {
            p0 * (u * u) + p1 * (2.0 * u * t) + p2 * (t * t)
        }
    };
    const STEPS: usize = 20;
    let mut best_d = f32::INFINITY;
    let mut prev = eval(0.0);
    for i in 1..=STEPS {
        let t0 = (i - 1) as f32 / STEPS as f32;
        let t1 = i as f32 / STEPS as f32;
        let cur = eval(t1);
        let ra = r0 + (r1 - r0) * t0;
        let rb = r0 + (r1 - r0) * t1;
        let seg_d = sd_uneven_capsule(p, prev, cur, ra, rb);
        best_d = best_d.min(seg_d);
        prev = cur;
    }
    best_d
}

fn star_polygon_points(
    cx: f32,
    cy: f32,
    r_outer: f32,
    r_inner: f32,
    points: u32,
) -> Vec<[f32; 2]> {
    let n = points.max(3) as usize;
    let total = n * 2;
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * (std::f32::consts::PI / n as f32);
        let r = if i % 2 == 0 { r_outer } else { r_inner };
        out.push([cx + angle.cos() * r, cy + angle.sin() * r]);
    }
    out
}

fn sd_arc(p: Vec2, r: f32, start_deg: f32, end_deg: f32, half_thick: f32) -> f32 {
    let mid_deg = (start_deg + end_deg) * 0.5;
    let half_span = ((end_deg - start_deg).abs() * 0.5).clamp(0.5, 179.9);
    let mid_rad = mid_deg.to_radians();
    let (ms, mc) = mid_rad.sin_cos();
    let local = Vec2::new(p.x * mc + p.y * ms, -p.x * ms + p.y * mc);
    let q = Vec2::new(local.x, local.y.abs());
    let ap = half_span.to_radians();
    let sc = Vec2::new(ap.cos(), ap.sin());
    if sc.y * q.x > sc.x * q.y {
        (q - sc * r).length() - half_thick
    } else {
        (q.length() - r).abs() - half_thick
    }
}

fn default_scale() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_star_points() -> u32 {
    5
}

fn default_smooth_k() -> f32 {
    12.0
}
