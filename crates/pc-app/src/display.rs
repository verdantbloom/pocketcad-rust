use std::collections::HashMap;

use pc_eval::Solid;
use pc_geom::mesh::{dot, sub};
use pc_geom::{Aabb, Vec3};

/// Position and normal of one corner.
pub type Corner = [f32; 6];

/// What the view draws for a solid. Coordinates are relative to `centre`, to stay exact in float32.
pub struct DisplayMesh {
    pub bounds: Aabb,
    pub centre: Vec3,
    /// Three per triangle, not shared, for flat shading.
    pub corners: Vec<Corner>,
    /// Pairs of end points.
    pub edges: Vec<[f32; 3]>,
}

/// Within one curved face, edges between facets that meet at less than 4 degrees are not drawn.
/// Otherwise a sphere with many segments would be solid black. Edges between faces are always drawn.
const SMOOTH_COS: f64 = 0.997_564;
const FLAT_COS: f64 = 1.0 - 1e-10;

impl DisplayMesh {
    pub fn new(solid: &Solid) -> Self {
        let mesh = &solid.mesh;
        let centre = solid.bounds.centre();
        let place = |v: u32| sub(mesh.positions[v as usize], centre).map(|x| x as f32);
        let normals: Vec<Vec3> = mesh.triangles.iter().map(|&t| mesh.normal(t)).collect();

        let mut corners = Vec::with_capacity(3 * mesh.triangles.len());
        let mut edges = Vec::new();
        let mut waiting: HashMap<(u32, u32), usize> = HashMap::new();
        for (t, triangle) in mesh.triangles.iter().enumerate() {
            let [nx, ny, nz] = normals[t].map(|x| x as f32);
            for (i, &a) in triangle.iter().enumerate() {
                let [x, y, z] = place(a);
                corners.push([x, y, z, nx, ny, nz]);

                let b = triangle[(i + 1) % 3];
                let Some(other) = waiting.remove(&(b, a)) else {
                    waiting.insert((a, b), t);
                    continue;
                };
                let (f, g) = (mesh.facet_of_triangle[t], mesh.facet_of_triangle[other]);
                let same_face = mesh.facets[f as usize] == mesh.facets[g as usize];
                let limit = if same_face { SMOOTH_COS } else { FLAT_COS };
                if f != g && dot(normals[t], normals[other]) <= limit {
                    edges.extend([place(a), place(b)]);
                }
            }
        }
        Self { bounds: solid.bounds, centre, corners, edges }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_doc::{Document, FeatureType};
    use pc_eval::Evaluator;
    use pc_kernel::ManifoldKernel;

    fn display(doc: &Document) -> DisplayMesh {
        DisplayMesh::new(&Evaluator::new(ManifoldKernel).evaluate(doc).solid.expect("solid"))
    }

    #[test]
    fn a_box_has_twelve_edges() {
        let d = display(&Document::default());
        assert_eq!((d.corners.len(), d.edges.len()), (36, 24));
        assert_eq!(d.centre, [0.0, 0.0, 10.0]);
    }

    #[test]
    fn fine_curves_are_drawn_without_their_facets() {
        let cylinder = Document::default().with_new(FeatureType::Cylinder).expect("valid");
        // 32 facets meet at 11.25 degrees: two circles and 32 lines. 128 facets: only the circles.
        assert_eq!(display(&cylinder).edges.len() / 2, 96);
        let fine = cylinder.with_number(1, &["segments"], 128.0).expect("valid");
        assert_eq!(display(&fine).edges.len() / 2, 256);
    }
}
