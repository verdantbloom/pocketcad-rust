use std::collections::HashMap;
use std::sync::Arc;

use manifold_rust::linalg::{Mat3x4, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error, MeshGLP, OpType};
use pc_geom::mesh::Facet;
use pc_geom::{Affine, BooleanOp, Face, Mesh};

use crate::Kernel;

/// manifold-rust, a port of the Manifold library.
#[derive(Clone, Copy, Debug, Default)]
pub struct ManifoldKernel;

#[derive(Clone)]
pub struct Solid {
    manifold: Arc<Manifold>,
    /// Faces of the facets of every imported mesh in this solid, by the id the kernel gave that mesh.
    faces: HashMap<u32, Arc<[Face]>>,
}

fn checked(manifold: Manifold, faces: HashMap<u32, Arc<[Face]>>) -> Result<Solid, String> {
    match manifold.status() {
        Error::NoError => Ok(Solid { manifold: Arc::new(manifold), faces }),
        e => Err(format!("the geometry kernel reported \"{e:?}\"")),
    }
}

impl Kernel for ManifoldKernel {
    type Solid = Solid;

    fn import(&self, mesh: &Mesh) -> Result<Solid, String> {
        let id = Manifold::reserve_ids(1);
        let input = MeshGLP::<f64, u32> {
            num_prop: 3,
            vert_properties: mesh.positions.as_flattened().to_vec(),
            tri_verts: mesh.triangles.as_flattened().to_vec(),
            run_index: vec![0, 3 * mesh.triangles.len() as u32],
            run_original_id: vec![id],
            face_id: mesh.facet_of_triangle.clone(),
            ..Default::default()
        };
        let faces = mesh.facets.iter().map(|f| f.face).collect();
        checked(Manifold::from_mesh_glp(&input), HashMap::from([(id, faces)]))
    }

    fn transform(&self, solid: &Solid, by: &Affine) -> Result<Solid, String> {
        let [x, y, z] = by.columns.map(vector);
        let matrix = Mat3x4::from_cols(x, y, z, vector(by.translate));
        checked(solid.manifold.transform(&matrix), solid.faces.clone())
    }

    fn boolean(&self, op: BooleanOp, solids: &[&Solid]) -> Result<Solid, String> {
        let op = match op {
            BooleanOp::Union => OpType::Add,
            BooleanOp::Subtract => OpType::Subtract,
            BooleanOp::Intersect => OpType::Intersect,
        };
        let (first, rest) = solids.split_first().ok_or("a boolean needs at least one solid")?;
        let mut result = (*first).clone();
        for solid in rest {
            let mut faces = result.faces;
            faces.extend(solid.faces.iter().map(|(id, f)| (*id, f.clone())));
            result = checked(result.manifold.boolean(&solid.manifold, op), faces)?;
        }
        Ok(result)
    }

    fn export(&self, solid: &Solid) -> Mesh {
        let m = solid.manifold.get_mesh_glp::<f64, u32>(-1);
        let stride = m.num_prop.max(3) as usize;
        let positions: Vec<[f64; 3]> =
            m.vert_properties.chunks_exact(stride).map(|p| [p[0], p[1], p[2]]).collect();
        // The kernel may list one corner several times and say which copies belong together. Join them.
        let mut target: Vec<u32> = (0..positions.len() as u32).collect();
        for (&from, &to) in m.merge_from_vert.iter().zip(&m.merge_to_vert) {
            target[from as usize] = to;
        }
        let triangles: Vec<[u32; 3]> =
            m.tri_verts.as_chunks::<3>().0.iter().map(|t| t.map(|v| target[v as usize])).collect();

        let mut facets = Vec::new();
        let mut facet_of_triangle = vec![0; triangles.len()];
        for (part, id) in m.run_original_id.iter().enumerate() {
            let faces = solid.faces.get(id);
            let mut known = HashMap::new();
            for t in m.run_index[part] as usize / 3..m.run_index[part + 1] as usize / 3 {
                let source = m.face_id[t];
                facet_of_triangle[t] = *known.entry(source).or_insert_with(|| {
                    let face = faces.and_then(|f| f.get(source as usize)).copied();
                    facets.push(Facet { part: part as u32, face: face.unwrap_or(Face::Surface) });
                    facets.len() as u32 - 1
                });
            }
        }
        Mesh { positions, triangles, facet_of_triangle, facets }
    }
}

fn vector([x, y, z]: pc_geom::Vec3) -> Vec3 {
    Vec3::new(x, y, z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_geom::primitives::cuboid;
    use std::collections::HashSet;

    const K: ManifoldKernel = ManifoldKernel;

    fn moved(size: pc_geom::Vec3, to: pc_geom::Vec3) -> Solid {
        let solid = K.import(&cuboid(size)).expect("import");
        K.transform(&solid, &Affine::from_translate_rotate(to, [0.0; 3])).expect("transform")
    }

    fn check(op: BooleanOp, a: &Solid, b: &Solid, volume: f64) -> Mesh {
        let mesh = K.export(&K.boolean(op, &[a, b]).expect("boolean"));
        assert_eq!(mesh.check_closed(), Ok(()));
        assert!((mesh.volume() - volume).abs() < 1e-9, "{op:?}: {} is not {volume}", mesh.volume());
        assert_eq!(mesh.facet_of_triangle.len(), mesh.triangles.len());
        mesh
    }

    #[test]
    fn shared_walls_and_flush_faces_work() {
        let a = moved([10.0; 3], [0.0; 3]);
        // Side by side, sharing a wall.
        check(BooleanOp::Union, &a, &moved([10.0; 3], [10.0, 0.0, 0.0]), 2000.0);
        // The same box twice.
        check(BooleanOp::Union, &a, &a, 1000.0);
        check(BooleanOp::Intersect, &a, &a, 1000.0);
        assert!(check(BooleanOp::Subtract, &a, &a, 0.0).triangles.is_empty());
        // A pocket flush with the top face.
        check(BooleanOp::Subtract, &a, &moved([4.0, 4.0, 5.0], [0.0, 0.0, 5.0]), 920.0);
    }

    #[test]
    fn faces_keep_their_names_through_booleans() {
        let base = K.import(&cuboid([40.0, 40.0, 10.0])).expect("import");
        let hole = K.import(&pc_geom::primitives::cylinder(5.0, 30.0, 16).expect("mesh")).expect("import");
        let below = Affine::from_translate_rotate([0.0, 0.0, -10.0], [0.0; 3]);
        let mesh = check(
            BooleanOp::Subtract,
            &base,
            &K.transform(&hole, &below).expect("transform"),
            16_000.0 - 8.0 * 25.0 * 22.5_f64.to_radians().sin() * 10.0,
        );
        let walls = mesh.facets.iter().filter(|f| f.face == Face::Side).count();
        assert_eq!(walls, 16);
        let names: HashSet<Face> = mesh.facets.iter().map(|f| f.face).collect();
        assert_eq!(names.len(), 7, "six box faces and the hole wall: {names:?}");
        for (t, f) in mesh.triangles.iter().zip(&mesh.facet_of_triangle) {
            let on_top = mesh.corners(*t).iter().all(|p| p[2] == 10.0);
            assert_eq!(on_top, mesh.facets[*f as usize].face == Face::ZMax);
        }
    }
}
