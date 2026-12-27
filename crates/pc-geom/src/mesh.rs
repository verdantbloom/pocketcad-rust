use crate::Vec3;

/// Which face of its feature a flat facet belongs to. Names follow the shared format's face table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    XMin,
    XMax,
    YMin,
    YMax,
    ZMin,
    ZMax,
    Bottom,
    Top,
    /// The one curved wall of a cylinder.
    Side,
    /// The wall on edge i of an extruded polygon.
    SideOfEdge(u32),
    /// The wall made by entity i of a padded sketch.
    SideOfEntity(u32),
    /// What a round or bevel made of side i of its prism: the entity of a pad, the edge of an extrude as written, a
    /// side of a box counted from y-, or 0 for a cylinder.
    Rim(u32),
    /// The whole of a sphere.
    Surface,
}

/// An indexed triangle mesh, counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// For each triangle, the flat facet it is part of: an index into `facets`.
    pub facet_of_triangle: Vec<u32>,
    pub facets: Vec<Facet>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facet {
    /// Tells apart the solids that went into a boolean, even two copies of the same one.
    pub part: u32,
    pub face: Face,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn size(&self) -> Vec3 {
        std::array::from_fn(|k| self.max[k] - self.min[k])
    }

    pub fn centre(&self) -> Vec3 {
        std::array::from_fn(|k| self.min[k] / 2.0 + self.max[k] / 2.0)
    }

    pub fn diagonal(&self) -> f64 {
        length(self.size())
    }
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn length(v: Vec3) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

impl Mesh {
    pub fn corners(&self, triangle: [u32; 3]) -> [Vec3; 3] {
        triangle.map(|v| self.positions[v as usize])
    }

    /// Unit normal; zero when the triangle has no area.
    pub fn normal(&self, triangle: [u32; 3]) -> Vec3 {
        let [a, b, c] = self.corners(triangle);
        let n = cross(sub(b, a), sub(c, a));
        let l = length(n);
        if l > 0.0 { n.map(|x| x / l) } else { [0.0; 3] }
    }

    /// Signed volume, from tetrahedra to the first used vertex, which keeps far-away solids accurate.
    pub fn volume(&self) -> f64 {
        let Some(first) = self.triangles.first() else {
            return 0.0;
        };
        let origin = self.positions[first[0] as usize];
        let mut six = 0.0;
        for &t in &self.triangles {
            let [a, b, c] = self.corners(t).map(|p| sub(p, origin));
            six += dot(a, cross(b, c));
        }
        six / 6.0
    }

    pub fn area(&self) -> f64 {
        let double = |&t: &[u32; 3]| {
            let [a, b, c] = self.corners(t);
            length(cross(sub(b, a), sub(c, a)))
        };
        self.triangles.iter().map(double).sum::<f64>() / 2.0
    }

    /// Bounds of the vertices that triangles use; none for an empty mesh.
    pub fn bounds(&self) -> Option<Aabb> {
        let first = self.positions[self.triangles.first()?[0] as usize];
        let mut b = Aabb { min: first, max: first };
        for p in self.triangles.iter().flat_map(|&t| self.corners(t)) {
            for k in 0..3 {
                b.min[k] = b.min[k].min(p[k]);
                b.max[k] = b.max[k].max(p[k]);
            }
        }
        Some(b)
    }

    /// Checks that every directed edge is matched by exactly one opposite edge. Says what is wrong if not.
    pub fn check_closed(&self) -> Result<(), String> {
        // All edges, grouped by the vertex they start from: those of v end at ends[first[v]..first[v + 1]].
        let count = self.positions.len();
        let mut first = vec![0_usize; count + 1];
        for &v in self.triangles.iter().flatten() {
            first[v as usize + 1] += 1;
        }
        for v in 0..count {
            first[v + 1] += first[v];
        }
        let mut next = first.clone();
        let mut ends = vec![0_u32; 3 * self.triangles.len()];
        for t in &self.triangles {
            for e in 0..3 {
                let slot = &mut next[t[e] as usize];
                ends[*slot] = t[(e + 1) % 3];
                *slot += 1;
            }
        }
        for v in 0..count {
            let own = &mut ends[first[v]..first[v + 1]];
            own.sort_unstable();
            if own.contains(&(v as u32)) {
                return Err(format!("a triangle uses vertex {v} twice"));
            }
            if let Some(w) = own.windows(2).find(|w| w[0] == w[1]) {
                return Err(format!("edge {v}-{} is used twice in the same direction", w[0]));
            }
        }
        for v in 0..count {
            for &end in &ends[first[v]..first[v + 1]] {
                let back = &ends[first[end as usize]..first[end as usize + 1]];
                if back.binary_search(&(v as u32)).is_err() {
                    return Err(format!("edge {v}-{end} has no opposite"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives;

    #[test]
    fn a_missing_flipped_or_doubled_triangle_is_not_closed() {
        let good = primitives::cuboid([1.0, 2.0, 3.0]);
        assert_eq!(good.check_closed(), Ok(()));

        let mut open = good.clone();
        open.triangles.pop();
        assert!(open.check_closed().is_err());

        let mut flipped = good.clone();
        flipped.triangles[0].swap(0, 1);
        assert!(flipped.check_closed().is_err());

        let mut doubled = good.clone();
        doubled.triangles.push(doubled.triangles[0]);
        assert!(doubled.check_closed().is_err());

        let mut collapsed = good;
        collapsed.triangles.push([1, 1, 2]);
        assert!(collapsed.check_closed().is_err());
    }

    #[test]
    fn volume_is_accurate_far_from_the_origin() {
        let mut m = primitives::cuboid([1.0, 1.0, 1.0]);
        for p in &mut m.positions {
            *p = p.map(|x| x + 1e6);
        }
        assert!((m.volume() - 1.0).abs() < 1e-8);
    }

    #[test]
    fn an_empty_mesh_has_no_bounds() {
        assert_eq!(Mesh::default().bounds(), None);
        assert_eq!(Mesh::default().volume(), 0.0);
    }
}
