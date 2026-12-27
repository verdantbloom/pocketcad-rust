use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pc_doc::{Diagnostic, Document, ErrorCode, Feature, Shape};
use pc_geom::{Aabb, Affine, Mesh, primitives};
use pc_kernel::Kernel;

/// A closed solid that is not empty.
#[derive(Clone, Debug)]
pub struct Solid {
    pub mesh: Mesh,
    pub volume: f64,
    pub bounds: Aabb,
}

#[derive(Clone, Debug, Default)]
pub struct Evaluation {
    /// Present when the root gave a usable solid.
    pub solid: Option<Arc<Solid>>,
    pub problems: Vec<Diagnostic>,
    /// Features skipped because something they are built from failed.
    pub blocked: Vec<String>,
}

#[derive(Clone)]
struct Entry<S> {
    /// Stands for "this exact shape" in the keys of the features built on it.
    id: u64,
    solid: S,
}

/// Evaluates documents and remembers solids between calls. A feature is looked up by its type, its
/// numbers and its inputs, so an edit recalculates only that feature and what is built on it.
pub struct Evaluator<K: Kernel> {
    kernel: K,
    cache: HashMap<String, Entry<K::Solid>>,
    next_id: u64,
}

impl<K: Kernel> Evaluator<K> {
    pub fn new(kernel: K) -> Self {
        Self { kernel, cache: HashMap::new(), next_id: 0 }
    }

    /// One pass in document order. Features the root does not need are skipped.
    pub fn evaluate(&mut self, doc: &Document) -> Evaluation {
        let needed = reachable(doc);
        let mut done: HashMap<&str, Entry<K::Solid>> = HashMap::new();
        let mut used = HashMap::new();
        let mut out = Evaluation::default();
        for f in doc.features().iter().filter(|f| needed.contains(f.id.as_str())) {
            let inputs: Option<Vec<_>> =
                f.shape.inputs().iter().map(|id| done.get(id.as_str()).cloned()).collect();
            let Some(inputs) = inputs else {
                out.blocked.push(f.id.clone());
                continue;
            };
            match self.feature(f, &inputs, &mut used) {
                Ok(entry) => {
                    done.insert(&f.id, entry);
                }
                Err(e) => out.problems.push(kernel_problem(&f.id, &e)),
            }
        }
        self.cache = used;

        if let Some(root) = done.get(doc.root()) {
            match self.finish(&root.solid) {
                Ok(Some(solid)) => out.solid = Some(Arc::new(solid)),
                Ok(None) => out.problems.push(Diagnostic::feature(
                    ErrorCode::EmptyResult,
                    doc.root(),
                    "the result is empty, nothing is left to show.",
                )),
                Err(e) => out.problems.push(kernel_problem(doc.root(), &e)),
            }
        }
        out
    }

    /// None when the solid is empty.
    fn finish(&self, solid: &K::Solid) -> Result<Option<Solid>, String> {
        let mesh = self.kernel.export(solid);
        let volume = mesh.volume();
        if !volume.is_finite() {
            return Err("its volume is too large to calculate".into());
        }
        let Some(bounds) = mesh.bounds().filter(|_| volume > 0.0) else {
            return Ok(None);
        };
        mesh.check_closed().map_err(|e| format!("the result is not a closed solid: {e}"))?;
        Ok(Some(Solid { mesh, volume, bounds }))
    }

    fn feature(
        &mut self,
        f: &Feature,
        inputs: &[Entry<K::Solid>],
        used: &mut HashMap<String, Entry<K::Solid>>,
    ) -> Result<Entry<K::Solid>, String> {
        // A boolean with one input is that input.
        if let (Shape::Boolean { .. }, [only]) = (&f.shape, inputs) {
            return Ok(only.clone());
        }
        let key = cache_key(&f.shape, inputs.iter().map(|e| e.id));
        let entry = match used.get(&key).or_else(|| self.cache.get(&key)) {
            Some(entry) => entry.clone(),
            None => {
                self.next_id += 1;
                Entry { id: self.next_id, solid: self.build(&f.shape, inputs)? }
            }
        };
        used.insert(key, entry.clone());
        Ok(entry)
    }

    fn build(&self, shape: &Shape, inputs: &[Entry<K::Solid>]) -> Result<K::Solid, String> {
        let mesh = match shape {
            Shape::Transform { translate, rotate, .. } => {
                return self
                    .kernel
                    .transform(&inputs[0].solid, &Affine::from_translate_rotate(*translate, *rotate));
            }
            Shape::Boolean { op, .. } => {
                let solids: Vec<&K::Solid> = inputs.iter().map(|e| &e.solid).collect();
                return self.kernel.boolean(*op, &solids);
            }
            Shape::Box { size } => Some(primitives::cuboid(*size)),
            Shape::Cylinder { r, h, segments } => primitives::cylinder(*r, *h, *segments),
            Shape::Sphere { r, segments } => Some(primitives::sphere(*r, *segments)),
            Shape::Extrude { points, h } => primitives::extrude(points, *h),
        };
        self.kernel.import(&mesh.ok_or("the outline could not be split into triangles")?)
    }
}

fn cache_key(shape: &Shape, inputs: impl Iterator<Item = u64>) -> String {
    let inputs: Vec<u64> = inputs.collect();
    match shape {
        // The ids of the inputs stand for their shapes; their names do not matter.
        Shape::Transform { translate, rotate, .. } => {
            format!("transform {translate:?} {rotate:?} {inputs:?}")
        }
        Shape::Boolean { op, .. } => format!("{op:?} {inputs:?}"),
        // Debug output of a double reads back to the same double, so different numbers never collide.
        primitive => format!("{primitive:?}"),
    }
}

fn reachable(doc: &Document) -> HashSet<&str> {
    let mut needed = HashSet::from([doc.root()]);
    // Inputs always come earlier, so one pass from the end finds everything.
    for f in doc.features().iter().rev() {
        if needed.contains(f.id.as_str()) {
            needed.extend(f.shape.inputs().iter().map(String::as_str));
        }
    }
    needed
}

fn kernel_problem(id: &str, e: &str) -> Diagnostic {
    Diagnostic::feature(ErrorCode::Kernel, id, format_args!("{e}."))
}
