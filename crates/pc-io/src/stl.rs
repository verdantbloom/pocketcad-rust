use pc_geom::Mesh;

const HEADER: &[u8] = b"pocketcad binary STL, units: mm";

/// Binary STL: 80-byte header, triangle count, then 50 bytes per triangle. Little-endian float32,
/// millimetres. Refuses a mesh that is not closed rather than writing a file a slicer would choke on.
pub fn write(mesh: &Mesh) -> Result<Vec<u8>, String> {
    mesh.check_closed().map_err(|e| format!("The solid is not closed: {e}."))?;
    let count = u32::try_from(mesh.triangles.len()).map_err(|_| "The solid has too many triangles.")?;
    let mut out = Vec::with_capacity(84 + 50 * mesh.triangles.len());
    out.extend_from_slice(HEADER);
    out.resize(80, 0);
    out.extend_from_slice(&count.to_le_bytes());
    for &t in &mesh.triangles {
        for v in std::iter::once(mesh.normal(t)).chain(mesh.corners(t)) {
            for x in v {
                let x = x as f32;
                if !x.is_finite() {
                    return Err("The solid is too large for the STL format.".into());
                }
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0; 2]); // attribute byte count
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pc_geom::primitives;
    use std::collections::HashMap;

    /// Reads an STL back and joins equal corners.
    fn read(bytes: &[u8]) -> Mesh {
        let count = u32::from_le_bytes(bytes[80..84].try_into().expect("4 bytes")) as usize;
        assert_eq!(bytes.len(), 84 + 50 * count);
        let mut mesh = Mesh::default();
        let mut known = HashMap::new();
        for record in bytes[84..].as_chunks::<50>().0 {
            let numbers: Vec<f32> =
                record[..48].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            let corner = |i: usize| -> [f32; 3] { numbers[3 * i..3 * i + 3].try_into().expect("3 numbers") };
            let triangle = [1, 2, 3].map(|i| {
                let p = corner(i);
                *known.entry(p.map(f32::to_bits)).or_insert_with(|| {
                    mesh.positions.push(p.map(f64::from));
                    mesh.positions.len() as u32 - 1
                })
            });
            mesh.triangles.push(triangle);
            let n = mesh.normal(triangle);
            for (written, computed) in corner(0).into_iter().zip(n) {
                assert!((f64::from(written) - computed).abs() < 1e-3);
            }
        }
        mesh
    }

    #[test]
    fn the_box_is_684_bytes_and_reads_back() {
        let bytes = write(&primitives::cuboid([10.0, 20.0, 30.0])).expect("stl");
        assert_eq!(bytes.len(), 684);
        assert!(bytes.starts_with(b"pocketcad"));
        let mesh = read(&bytes);
        assert_eq!(mesh.check_closed(), Ok(()));
        assert!((mesh.volume() - 6000.0).abs() <= 6000.0 * 1e-6);
    }

    #[test]
    fn curved_solids_read_back_closed() {
        let sphere = primitives::sphere(10.0, 32);
        let mesh = read(&write(&sphere).expect("stl"));
        assert_eq!(mesh.check_closed(), Ok(()));
        assert!((mesh.volume() / sphere.volume() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn open_or_huge_solids_are_refused() {
        let mut open = primitives::cuboid([1.0; 3]);
        open.triangles.pop();
        assert!(write(&open).expect_err("open").contains("not closed"));
        assert!(write(&primitives::cuboid([1e39, 1.0, 1.0])).expect_err("huge").contains("too large"));
    }
}
