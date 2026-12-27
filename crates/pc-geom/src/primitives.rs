//! The primitives and pads, built by the exact vertex rules of the shared format.

use crate::angle::{cos_deg, sin_deg};
use crate::mesh::{Face, Facet, Mesh};
use crate::polygon::{Region, signed_area, triangulate, triangulate_region};
use crate::{Vec2, Vec3};

#[derive(Default)]
struct Builder(Mesh);

impl Builder {
    fn vertex(&mut self, p: Vec3) -> u32 {
        self.0.positions.push(p);
        self.0.positions.len() as u32 - 1
    }

    /// One flat facet made of the given triangles.
    fn facet(&mut self, face: Face, triangles: impl IntoIterator<Item = [u32; 3]>) {
        let facet = self.0.facets.len() as u32;
        for t in triangles {
            self.0.triangles.push(t);
            self.0.facet_of_triangle.push(facet);
        }
        self.0.facets.push(Facet { part: 0, face });
    }

    fn quad(&mut self, face: Face, [a, b, c, d]: [u32; 4]) {
        self.facet(face, [[a, b, c], [a, c, d]]);
    }
}

/// The box: centred on x and y, from z = 0 to its height.
pub fn cuboid([x, y, z]: Vec3) -> Mesh {
    let mut b = Builder::default();
    let mut v = [0; 8];
    for (i, slot) in v.iter_mut().enumerate() {
        let (sx, sy) = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)][i % 4];
        *slot = b.vertex([sx * x, sy * y, if i < 4 { 0.0 } else { z }]);
    }
    b.quad(Face::ZMin, [v[0], v[3], v[2], v[1]]);
    b.quad(Face::ZMax, [v[4], v[5], v[6], v[7]]);
    b.quad(Face::YMin, [v[0], v[1], v[5], v[4]]);
    b.quad(Face::XMax, [v[1], v[2], v[6], v[5]]);
    b.quad(Face::YMax, [v[2], v[3], v[7], v[6]]);
    b.quad(Face::XMin, [v[3], v[0], v[4], v[7]]);
    b.0
}

/// A counter-clockwise ring raised from z = 0 to z = h. `side` names the wall on edge i of the ring.
fn prism(ring: &[Vec2], h: f64, side: impl Fn(usize) -> Face) -> Option<Mesh> {
    let n = ring.len() as u32;
    let mut b = Builder::default();
    for z in [0.0, h] {
        for &[x, y] in ring {
            b.vertex([x, y, z]);
        }
    }
    let cap = triangulate(ring)?;
    b.facet(Face::Bottom, cap.iter().map(|&[i, j, k]| [k, j, i]));
    b.facet(Face::Top, cap.iter().map(|t| t.map(|v| v + n)));
    for i in 0..n {
        let j = (i + 1) % n;
        b.quad(side(i as usize), [i, j, j + n, i + n]);
    }
    Some(b.0)
}

/// A simple polygon, either winding, raised from z = 0 to z = h. None when rounding defeats the caps.
pub fn extrude(points: &[Vec2], h: f64) -> Option<Mesh> {
    if signed_area(points) >= 0.0 {
        return prism(points, h, |i| Face::SideOfEdge(i as u32));
    }
    let n = points.len();
    let ring: Vec<Vec2> = points.iter().rev().copied().collect();
    // Reversing the points also reverses the edges: edge i of the ring was edge n-2-i of the input.
    prism(&ring, h, |i| Face::SideOfEdge(((2 * n - 2 - i) % n) as u32))
}

/// Flat regions raised from height `low` to `high`. `place` puts a point of the plane at a height into space, in a
/// right-handed frame. Side walls are named by what made their edge. None when rounding defeats the caps.
pub fn pad(regions: &[Region], low: f64, high: f64, place: impl Fn(Vec2, f64) -> Vec3) -> Option<Mesh> {
    let mut b = Builder::default();
    for region in regions {
        let (points, cap) = triangulate_region(region)?;
        let n = points.len() as u32;
        let base = b.0.positions.len() as u32;
        for w in [low, high] {
            for &p in &points {
                b.vertex(place(p, w));
            }
        }
        b.facet(Face::Bottom, cap.iter().map(|&[i, j, k]| [base + k, base + j, base + i]));
        b.facet(Face::Top, cap.iter().map(|t| t.map(|v| base + v + n)));
        let mut first = base;
        for ring in [&region.outer].into_iter().chain(&region.holes) {
            let count = ring.points.len() as u32;
            for (i, &side) in (0..count).zip(&ring.sides) {
                let (i, j) = (first + i, first + (i + 1) % count);
                b.quad(Face::SideOfEntity(side), [i, j, j + n, i + n]);
            }
            first += count;
        }
    }
    Some(b.0)
}

/// Regular prism on +Z; vertex k is at angle 360 * k / n.
pub fn cylinder(r: f64, h: f64, segments: u32) -> Option<Mesh> {
    let ring: Vec<Vec2> = (0..segments).map(|k| on_circle(r, k, segments)).collect();
    prism(&ring, h, |_| Face::Side)
}

fn on_circle(r: f64, k: u32, n: u32) -> Vec2 {
    let angle = 360.0 * f64::from(k) / f64::from(n);
    [r * cos_deg(angle), r * sin_deg(angle)]
}

/// UV sphere: n meridians, ceil(n / 2) bands, one vertex at each pole.
pub fn sphere(r: f64, segments: u32) -> Mesh {
    let n = segments;
    let m = n.div_ceil(2);
    let mut b = Builder::default();
    let north = b.vertex([0.0, 0.0, r]);
    for j in 1..m {
        let polar = 180.0 * f64::from(j) / f64::from(m);
        let (a, z) = (r * sin_deg(polar), r * cos_deg(polar));
        for k in 0..n {
            let [x, y] = on_circle(a, k, n);
            b.vertex([x, y, z]);
        }
    }
    let south = b.vertex([0.0, 0.0, -r]);
    let at = |j: u32, k: u32| 1 + (j - 1) * n + k % n;
    for k in 0..n {
        b.facet(Face::Surface, [[north, at(1, k), at(1, k + 1)]]);
        for j in 1..m - 1 {
            b.quad(Face::Surface, [at(j, k), at(j + 1, k), at(j + 1, k + 1), at(j, k + 1)]);
        }
        b.facet(Face::Surface, [[south, at(m - 1, k + 1), at(m - 1, k)]]);
    }
    b.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-12 * b.abs().max(1.0), "{a} is not {b}");
    }

    #[test]
    fn a_box_sits_on_the_ground() {
        let m = cuboid([10.0, 20.0, 30.0]);
        assert_eq!(m.check_closed(), Ok(()));
        close(m.volume(), 6000.0);
        let b = m.bounds().expect("bounds");
        assert_eq!((b.min, b.max), ([-5.0, -10.0, 0.0], [5.0, 10.0, 30.0]));
    }

    #[test]
    fn cylinders_match_the_formula_for_every_segment_count() {
        for n in (3..=64).chain([1023, 1024]) {
            let m = cylinder(5.0, 12.0, n).expect("cylinder");
            assert_eq!(m.check_closed(), Ok(()), "{n} segments");
            let f = f64::from(n);
            close(m.volume(), f / 2.0 * 25.0 * (360.0 / f).to_radians().sin() * 12.0);
            assert_eq!(m.positions[0], [5.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn spheres_match_the_formula_for_every_segment_count() {
        for n in (3..=64).chain([1023, 1024]) {
            let s = sphere(10.0, n);
            assert_eq!(s.check_closed(), Ok(()), "{n} segments");
            let (f, m) = (f64::from(n), n.div_ceil(2));
            let ring = |j: u32| {
                let p = (180.0 * f64::from(j) / f64::from(m)).to_radians();
                (10.0 * p.sin(), 10.0 * p.cos())
            };
            let sum: f64 = (0..m)
                .map(|j| {
                    let ((a, z), (b, y)) = (ring(j), ring(j + 1));
                    (z - y) * (a * a + a * b + b * b)
                })
                .sum();
            close(s.volume(), f / 6.0 * (360.0 / f).to_radians().sin() * sum);
        }
    }

    #[test]
    fn walls_are_named_after_the_edges_as_written() {
        let ccw = [[0.0, 0.0], [30.0, 0.0], [30.0, 10.0], [0.0, 20.0]];
        let cw: Vec<Vec2> = ccw.iter().rev().copied().collect();
        for points in [&ccw[..], &cw[..]] {
            let m = extrude(points, 5.0).expect("solid");
            assert_eq!(m.check_closed(), Ok(()));
            close(m.volume(), 2250.0);
            let mut seen = 0;
            for (t, &f) in m.triangles.iter().zip(&m.facet_of_triangle) {
                let Face::SideOfEdge(e) = m.facets[f as usize].face else {
                    continue;
                };
                seen += 1;
                let ends = [points[e as usize], points[(e as usize + 1) % 4]];
                for c in m.corners(*t) {
                    assert!(ends.contains(&[c[0], c[1]]), "edge {e} has a corner at {c:?}");
                }
            }
            assert_eq!(seen, 8);
        }
    }
}
