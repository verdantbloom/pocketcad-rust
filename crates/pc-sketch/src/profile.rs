//! From the curves of a sketch to closed regions, on the straight segments the format prescribes.

use std::collections::HashMap;

use pc_geom::Vec2;
use pc_geom::angle::{cos_deg, sin_deg};
use pc_geom::polygon::{Loop, Region, contains, segment_distance, signed_area};

use crate::model::{EntityKind, SAME, Sketch, distance};

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileError {
    /// A part of a sentence; it quotes the ids it names.
    pub message: String,
    /// The entities at fault, by position.
    pub entities: Vec<usize>,
}

/// The vertices of a curve: of a line or arc from its first to its second end, of a circle all of them once. `at`
/// gives the place of a point.
pub fn polyline(kind: &EntityKind, at: impl Fn(usize) -> Vec2) -> Vec<Vec2> {
    match *kind {
        EntityKind::Point { at } => vec![at],
        EntityKind::Line { a, b } => vec![at(a), at(b)],
        EntityKind::Circle { center, r, segments } => {
            let [x, y] = at(center);
            (0..segments)
                .map(|k| {
                    let angle = 360.0 * f64::from(k) / f64::from(segments);
                    [x + r * cos_deg(angle), y + r * sin_deg(angle)]
                })
                .collect()
        }
        EntityKind::Arc { center, start, end, segments } => {
            let ([x, y], s, e) = (at(center), at(start), at(end));
            let r = distance([x, y], s);
            let from = (s[1] - y).atan2(s[0] - x);
            let sweep = ((e[1] - y).atan2(e[0] - x) - from).rem_euclid(std::f64::consts::TAU);
            let mut out = vec![s];
            out.extend((1..segments).map(|k| {
                let angle = from + sweep * f64::from(k) / f64::from(segments);
                [x + r * angle.cos(), y + r * angle.sin()]
            }));
            out.push(e);
            out
        }
    }
}

/// The solid parts of a sketch: outer loops counter-clockwise, each with the holes directly inside it. Every edge
/// remembers its entity.
pub fn profile(sketch: &Sketch) -> Result<Vec<Region>, ProfileError> {
    let fault = |message: String, entities: Vec<usize>| Err(ProfileError { message, entities });
    let id = |e: usize| &sketch.entities[e].id;
    let live = || sketch.entities.iter().enumerate().filter(|(_, e)| !e.construction);
    let chains: Vec<(usize, [usize; 2])> = live().filter_map(|(i, e)| Some((i, e.kind.ends()?))).collect();

    // Join the ends: node[p] is the first listed point in the same place, also through a chain of others.
    let mut ends: Vec<usize> = chains.iter().flat_map(|c| c.1).collect();
    ends.sort_unstable();
    ends.dedup();
    let mut node: HashMap<usize, usize> = ends.iter().map(|&p| (p, p)).collect();
    let mut by_x = ends.clone();
    by_x.sort_by(|&p, &q| sketch.at(p)[0].total_cmp(&sketch.at(q)[0]));
    for (i, &p) in by_x.iter().enumerate() {
        for &q in by_x[i + 1..].iter().take_while(|&&q| sketch.at(q)[0] - sketch.at(p)[0] <= SAME) {
            let (a, b) = (node[&p], node[&q]);
            if a != b && distance(sketch.at(p), sketch.at(q)) <= SAME {
                node.values_mut().filter(|n| **n == a.max(b)).for_each(|n| *n = a.min(b));
            }
        }
    }
    let at = |p: usize| sketch.at(node.get(&p).copied().unwrap_or(p));

    let mut meeting: HashMap<usize, Vec<usize>> = HashMap::new();
    for (c, (entity, [a, b])) in chains.iter().enumerate() {
        if node[a] == node[b] {
            return fault(format!("\"{}\" starts and ends in the same place", id(*entity)), vec![*entity]);
        }
        meeting.entry(node[a]).or_default().push(c);
        meeting.entry(node[b]).or_default().push(c);
    }
    let mut wrong: Vec<_> = meeting.iter().filter(|(_, curves)| curves.len() != 2).collect();
    wrong.sort();
    if let Some((point, curves)) = wrong.first() {
        let entities: Vec<usize> = curves.iter().map(|&c| chains[c].0).collect();
        let message = match entities[..] {
            [one] => format!("the outline is open at point \"{}\", the end of \"{}\"", id(**point), id(one)),
            _ => {
                let names: Vec<String> = entities.iter().map(|&e| format!("\"{}\"", id(e))).collect();
                format!("{} curves meet at point \"{}\": {}", names.len(), id(**point), names.join(", "))
            }
        };
        return fault(message, entities);
    }

    let mut loops: Vec<Loop> = Vec::new();
    for (i, e) in live().filter(|(_, e)| matches!(e.kind, EntityKind::Circle { .. })) {
        let points = polyline(&e.kind, at);
        loops.push(Loop { sides: vec![i as u32; points.len()], points });
    }
    let mut used = vec![false; chains.len()];
    for first in 0..chains.len() {
        if used[first] {
            continue;
        }
        let start = node[&chains[first].1[0]];
        let (mut here, mut c) = (start, first);
        let mut ring = Loop::default();
        loop {
            used[c] = true;
            let (entity, [a, b]) = chains[c];
            let mut path = polyline(&sketch.entities[entity].kind, at);
            let (a, b) = (node[&a], node[&b]);
            if here != a {
                path.reverse();
            }
            path.pop();
            ring.sides.extend(vec![entity as u32; path.len()]);
            ring.points.extend(path);
            here = if here == a { b } else { a };
            if here == start {
                break;
            }
            // Exactly two curves meet here; go on along the other one.
            let two = &meeting[&here];
            c = if two[0] == c { two[1] } else { two[0] };
        }
        if ring.points.len() < 3 {
            let entity = chains[first].0;
            return fault(format!("the loop through \"{}\" has no area", id(entity)), vec![entity]);
        }
        loops.push(ring);
    }
    if loops.is_empty() {
        return fault("there is no closed outline in it".into(), vec![]);
    }
    if let Some((a, b)) = contact(&loops.iter().collect::<Vec<_>>()) {
        let (a, b) = (a as usize, b as usize);
        let message = if a == b {
            format!("the outline crosses or touches itself at \"{}\"", id(a))
        } else {
            format!("\"{}\" and \"{}\" cross or touch", id(a), id(b))
        };
        return fault(message, vec![a, b]);
    }
    Ok(nest(loops))
}

/// The names of two sides whose segments come too close together, or of one with a segment that is too short.
pub fn contact(loops: &[&Loop]) -> Option<(u32, u32)> {
    struct Edge {
        ring: usize,
        index: usize,
        a: Vec2,
        b: Vec2,
        low: f64,
        high: f64,
    }
    let mut edges = Vec::new();
    for (ring, l) in loops.iter().enumerate() {
        for (index, &a) in l.points.iter().enumerate() {
            let b = l.points[(index + 1) % l.points.len()];
            // Written so that NaN fails.
            if !(distance(a, b) > SAME) {
                return Some((l.sides[index], l.sides[index]));
            }
            edges.push(Edge { ring, index, a, b, low: a[0].min(b[0]), high: a[0].max(b[0]) });
        }
    }
    // Sorted by left end, only edges that overlap in x need comparing.
    edges.sort_by(|e, f| e.low.total_cmp(&f.low));
    for (i, e) in edges.iter().enumerate() {
        for f in edges[i + 1..].iter().take_while(|f| f.low <= e.high + SAME) {
            if f.a[1].min(f.b[1]) > e.a[1].max(e.b[1]) + SAME
                || e.a[1].min(e.b[1]) > f.a[1].max(f.b[1]) + SAME
            {
                continue;
            }
            let n = loops[e.ring].points.len();
            let point = |p: Vec2, a: Vec2, b: Vec2| segment_distance(p, p, a, b);
            let gap = if e.ring == f.ring && (e.index + 1) % n == f.index {
                point(f.b, e.a, e.b).min(point(e.a, f.a, f.b))
            } else if e.ring == f.ring && (f.index + 1) % n == e.index {
                point(e.b, f.a, f.b).min(point(f.a, e.a, e.b))
            } else {
                segment_distance(e.a, e.b, f.a, f.b)
            };
            if !(gap > SAME) {
                return Some((loops[e.ring].sides[e.index], loops[f.ring].sides[f.index]));
            }
        }
    }
    None
}

/// Sorts loops that do not touch into solid parts and their holes.
fn nest(loops: Vec<Loop>) -> Vec<Region> {
    let around: Vec<Vec<usize>> = loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            (0..loops.len()).filter(|&o| o != i && contains(&loops[o].points, l.points[0])).collect()
        })
        .collect();
    let mut region_of = HashMap::new();
    let mut regions = Vec::new();
    for (i, l) in loops.iter().enumerate().filter(|(i, _)| around[*i].len().is_multiple_of(2)) {
        region_of.insert(i, regions.len());
        regions.push(Region { outer: l.clone().turned(signed_area(&l.points) < 0.0), holes: vec![] });
    }
    for (i, l) in loops.iter().enumerate().filter(|(i, _)| !around[*i].len().is_multiple_of(2)) {
        // The loop directly around a hole is the one with the most loops around itself.
        let outer = around[i].iter().max_by_key(|&&o| around[o].len()).expect("a hole is inside something");
        regions[region_of[outer]].holes.push(l.clone().turned(signed_area(&l.points) > 0.0));
    }
    regions
}
