use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pc_doc::{Diagnostic, Document, ErrorCode, Feature, Rim, Shape};
use pc_geom::{Aabb, Affine, Mesh, primitives};
use pc_kernel::Kernel;
use pc_sketch::{EntityKind, Sketch};

use crate::rims::{Prism, rims_key};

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
        for f in doc.features().iter().filter(|f| needed.contains(f.id.as_str()) && f.shape.is_solid()) {
            let solids = solid_inputs(&f.shape);
            let inputs: Option<Vec<_>> = solids.iter().map(|id| done.get(id.as_str()).cloned()).collect();
            let Some(inputs) = inputs else {
                out.blocked.push(f.id.clone());
                continue;
            };
            match self.feature(doc, f, &inputs, &mut used) {
                Ok(entry) => {
                    done.insert(&f.id, entry);
                }
                Err(problem) => {
                    // A round or bevel also reports what is wrong with the steps under it.
                    if problem.feature.as_ref() != Some(&f.id) {
                        out.blocked.push(f.id.clone());
                    }
                    if !out.problems.contains(&problem) {
                        out.problems.push(problem);
                    }
                }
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
        doc: &Document,
        f: &Feature,
        inputs: &[Entry<K::Solid>],
        used: &mut HashMap<String, Entry<K::Solid>>,
    ) -> Result<Entry<K::Solid>, Diagnostic> {
        // A boolean with one input is that input.
        if let (Shape::Boolean { .. }, [only]) = (&f.shape, inputs) {
            return Ok(only.clone());
        }
        // A prism with rims is built in one go, whatever steps it was made in.
        let chain = match f.shape {
            Shape::Pad { .. } | Shape::Rim(_) => doc.position(&f.id).and_then(|i| doc.chain(i)),
            _ => None,
        };
        let chain = chain.map(|(prism, rims)| (prism, rims_of(doc, &rims)));
        let key = match &chain {
            Some((prism, rims)) => chain_key(doc, *prism, rims),
            None => Some(cache_key(&f.shape, inputs.iter().map(|e| e.id))),
        };
        let known = key.as_ref().and_then(|key| used.get(key).or_else(|| self.cache.get(key)));
        let entry = match known {
            Some(entry) => entry.clone(),
            None => {
                let solid = match &chain {
                    Some((prism, rims)) => self.prism(&Prism::new(doc, *prism)?, &f.id, rims)?,
                    None => self.build(&f.shape, inputs).map_err(|e| kernel_problem(&f.id, &e))?,
                };
                self.next_id += 1;
                Entry { id: self.next_id, solid }
            }
        };
        used.extend(key.map(|key| (key, entry.clone())));
        Ok(entry)
    }

    fn prism(&self, prism: &Prism<'_>, id: &str, rims: &[(&str, &Rim)]) -> Result<K::Solid, Diagnostic> {
        let mesh = if rims.is_empty() {
            primitives::pad(&prism.regions, prism.low, prism.high, |p, w| prism.place(p, w))
                .ok_or_else(|| kernel_problem(id, "the outline could not be split into triangles"))?
        } else {
            prism.solid(rims)?
        };
        self.kernel.import(&mesh).map_err(|e| kernel_problem(id, &e))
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
            Shape::Sketch(_) | Shape::Pad { .. } | Shape::Rim(_) => unreachable!("handled before"),
        };
        self.kernel.import(&mesh.ok_or("the outline could not be split into triangles")?)
    }
}

/// The features whose solids one is built from. A round or bevel starts from the outline of its prism instead.
fn solid_inputs(shape: &Shape) -> &[String] {
    match shape {
        Shape::Transform { .. } | Shape::Boolean { .. } => shape.inputs(),
        _ => &[],
    }
}

fn rims_of<'a>(doc: &'a Document, rims: &[usize]) -> Vec<(&'a str, &'a Rim)> {
    let rim = |&i: &usize| match &doc.features()[i] {
        Feature { id, shape: Shape::Rim(rim) } => Some((id.as_str(), rim)),
        _ => None,
    };
    rims.iter().filter_map(rim).collect()
}

fn chain_key(doc: &Document, prism: usize, rims: &[(&str, &Rim)]) -> Option<String> {
    let shape = &doc.features()[prism].shape;
    let sketch = match shape {
        Shape::Pad { sketch, .. } => doc.position(sketch).and_then(|i| doc.sketch(i)),
        _ => None,
    };
    let base = sketch.map_or_else(|| cache_key(shape, std::iter::empty()), |sketch| pad_key(shape, sketch));
    Some(base + &rims_key(sketch, rims)?)
}

/// The constraints of a sketch, its construction curves and the names in it do not matter to a pad, but the order
/// of the entities does.
fn pad_key(shape: &Shape, sketch: &Sketch) -> String {
    let Shape::Pad { h, h2, .. } = shape else { unreachable!("only pads have a sketch") };
    let mut key = format!("pad {h:?} {h2:?} {:?} {:?}", sketch.plane, sketch.offset);
    for e in &sketch.entities {
        let drawn = !e.construction || matches!(e.kind, EntityKind::Point { .. });
        key += &if drawn { format!(" {:?}", e.kind) } else { " -".into() };
    }
    key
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
            needed.extend(solid_inputs(&f.shape).iter().map(String::as_str));
        }
    }
    needed
}

fn kernel_problem(id: &str, e: &str) -> Diagnostic {
    Diagnostic::feature(ErrorCode::Kernel, id, format_args!("{e}."))
}
