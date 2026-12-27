//! Finds coordinates that meet the constraints of a sketch, close to the ones it has: Levenberg-Marquardt on each
//! group of unknowns that hang together. Free motion, needless and conflicting constraints are as SPEC.md defines.

use crate::equations::{Equation, Row, Unknowns, equations};
use crate::linear::{removable, row_space, solve_damped};
use crate::model::Sketch;

/// Largest residual of a satisfied constraint.
pub const SOLVED: f64 = 1e-8;
/// A constraint with a larger residual at the best compromise takes part in a conflict.
const CONFLICT: f64 = 1e-4;
/// Where the solver stops trying to get closer.
const AIM: f64 = 1e-13;

/// Why there are no new coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// These constraints, by position, cannot all hold.
    Conflicting(Vec<usize>),
    /// The constraints can hold only when a line or a radius shrinks to nothing.
    Collapsed,
    /// The sketch has a constraint, at this position, that this app does not know.
    Unknown(usize),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Degrees of freedom.
    pub dof: usize,
    /// Positions of the constraints that could each be left out without freeing anything.
    pub redundant: Vec<usize>,
    /// For each entity, whether nothing about it can still move.
    pub settled: Vec<bool>,
    /// The largest residual. Above `SOLVED`, the stored coordinates do not meet the constraints.
    pub worst: f64,
}

/// Unknowns that hang together, and the equations between them.
#[derive(Clone, Debug)]
struct Group {
    unknowns: Vec<usize>,
    equations: Vec<usize>,
}

#[derive(Clone, Debug)]
struct System {
    unknowns: Unknowns,
    equations: Vec<Equation>,
    groups: Vec<Group>,
    /// Position of each unknown within its group.
    place: Vec<usize>,
}

/// Pulls an unknown toward a value, without insisting.
#[derive(Clone, Copy, Debug)]
struct Pull {
    unknown: usize,
    to: f64,
}

const PULL_WEIGHT: f64 = 0.1;

fn worst(rows: &[Row]) -> f64 {
    // `max` would lose a NaN.
    rows.iter().map(|r| r.value.abs()).fold(0.0, |a, b| if b > a || b.is_nan() { b } else { a })
}

impl System {
    fn new(sketch: &Sketch) -> Self {
        let unknowns = Unknowns::of(sketch);
        let equations = equations(sketch, &unknowns);
        let values = unknowns.read(sketch);

        // Union by the smallest unknown of each group.
        let mut parent: Vec<usize> = (0..unknowns.count).collect();
        fn top(parent: &mut [usize], mut u: usize) -> usize {
            while parent[u] != u {
                parent[u] = parent[parent[u]];
                u = parent[u];
            }
            u
        }
        let rows: Vec<Row> = equations.iter().map(|e| e.row(&values)).collect();
        for row in &rows {
            let first = row.derivatives()[0].0;
            for &(u, _) in row.derivatives() {
                let (a, b) = (top(&mut parent, first), top(&mut parent, u));
                parent[a.max(b)] = a.min(b);
            }
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut group_of = vec![usize::MAX; unknowns.count];
        let mut place = vec![0; unknowns.count];
        for u in 0..unknowns.count {
            let t = top(&mut parent, u);
            if t == u {
                group_of[u] = groups.len();
                groups.push(Group { unknowns: vec![], equations: vec![] });
            }
            let group = &mut groups[group_of[t]];
            place[u] = group.unknowns.len();
            group.unknowns.push(u);
        }
        for (i, row) in rows.iter().enumerate() {
            let t = top(&mut parent, row.derivatives()[0].0);
            groups[group_of[t]].equations.push(i);
        }
        Self { unknowns, equations, groups, place }
    }

    fn rows(&self, group: &Group, values: &[f64]) -> Vec<Row> {
        group.equations.iter().map(|&e| self.equations[e].row(values)).collect()
    }

    fn worst(&self, values: &[f64]) -> f64 {
        worst(&self.equations.iter().map(|e| e.row(values)).collect::<Vec<_>>())
    }

    /// Goes down to the nearest least sum of squared residuals. Returns that sum.
    fn descend(&self, group: &Group, values: &mut [f64], pulls: &[Pull], rounds: usize) -> f64 {
        let n = group.unknowns.len();
        let own: Vec<Pull> =
            pulls.iter().copied().filter(|p| group.unknowns.binary_search(&p.unknown).is_ok()).collect();
        let cost = |rows: &[Row], values: &[f64]| {
            let pulled: f64 = own.iter().map(|p| (PULL_WEIGHT * (values[p.unknown] - p.to)).powi(2)).sum();
            rows.iter().map(|r| r.value * r.value).sum::<f64>() + pulled
        };
        let size = group.unknowns.iter().map(|&u| values[u].abs()).fold(1.0, f64::max);
        let aim = AIM.max(4.0 * f64::EPSILON * size);

        let mut rows = self.rows(group, values);
        let mut now = cost(&rows, values);
        let mut damping = 1e-3;
        let mut idle = 0;
        let (mut square, mut down, mut work) = (vec![0.0; n * n], vec![0.0; n], Vec::new());
        for _ in 0..rounds {
            if own.is_empty() && worst(&rows) <= aim || idle >= 8 {
                break;
            }
            square.fill(0.0);
            down.fill(0.0);
            for row in &rows {
                for &(u, du) in row.derivatives() {
                    let i = self.place[u];
                    down[i] -= du * row.value;
                    for &(v, dv) in row.derivatives() {
                        let j = self.place[v];
                        if j <= i {
                            square[i * n + j] += du * dv;
                        }
                    }
                }
            }
            for p in &own {
                let i = self.place[p.unknown];
                square[i * n + i] += PULL_WEIGHT * PULL_WEIGHT;
                down[i] -= PULL_WEIGHT * PULL_WEIGHT * (values[p.unknown] - p.to);
            }
            let mut moved = false;
            while damping < 1e10 {
                let mut step = down.clone();
                if solve_damped(&square, damping, &mut step, &mut work) {
                    let mut next = values.to_vec();
                    group.unknowns.iter().zip(&step).for_each(|(&u, s)| next[u] += s);
                    let next_rows = self.rows(group, &next);
                    let next_cost = cost(&next_rows, &next);
                    // False for NaN too.
                    if next_cost < now {
                        // Many tiny gains in a row mean that it has settled.
                        idle = if now - next_cost < 1e-13 * now { idle + 1 } else { 0 };
                        values.copy_from_slice(&next);
                        (rows, now) = (next_rows, next_cost);
                        damping = (damping / 10.0).max(1e-13);
                        moved = true;
                        break;
                    }
                }
                damping *= 10.0;
            }
            if !moved {
                break;
            }
        }
        now
    }

    /// Enough for slow cases in small groups, without freezing the app on large ones.
    fn rounds(group: &Group) -> usize {
        let n = group.unknowns.len().max(1);
        (400_000_000 / (n * n * n)).clamp(60, 3000)
    }

    /// Brings all residuals to 0 from `values`. On failure returns the best compromise.
    fn meet(&self, values: &[f64]) -> Result<Vec<f64>, Vec<f64>> {
        let mut out = values.to_vec();
        let mut failed = false;
        for group in &self.groups {
            if worst(&self.rows(group, &out)) <= SOLVED {
                continue;
            }
            let start = out.clone();
            let mut best = self.descend(group, &mut out, &[], Self::rounds(group));
            // From some places no direction leads down, although there is a solution: two parallel lines that should
            // be square, for example. Try again from slightly beside them.
            let mut random = 0x2545_f491_4f6c_dd1d_u64;
            for part in [0.002, 0.01, 0.05] {
                if worst(&self.rows(group, &out)) <= SOLVED {
                    break;
                }
                let mut other = start.clone();
                let (low, high) = group
                    .unknowns
                    .iter()
                    .fold((f64::MAX, f64::MIN), |(l, h), &u| (l.min(start[u]), h.max(start[u])));
                let reach = part * (high - low).max(1.0);
                for &u in &group.unknowns {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    other[u] += reach * ((random >> 11) as f64 / (1_u64 << 52) as f64 - 1.0);
                }
                let sum = self.descend(group, &mut other, &[], Self::rounds(group));
                if sum < best * (1.0 - 1e-6) || !best.is_finite() {
                    best = sum;
                    out = other;
                }
            }
            let left = worst(&self.rows(group, &out));
            // Written so that NaN fails.
            failed |= !(left <= SOLVED);
        }
        if failed { Err(out) } else { Ok(out) }
    }
}

impl System {
    /// Takes the noise of the arithmetic out of solved values: what only trembled is as it was `before`, and what
    /// moved gets no more than 12 decimals. Does nothing when the constraints would not be met as well.
    fn tidy(&self, values: &mut Vec<f64>, before: &[f64]) {
        let tidied: Vec<f64> = values
            .iter()
            .zip(before)
            .map(|(&value, &old)| {
                let round = (value * 1e12).round() / 1e12 + 0.0;
                let still = (value - old).abs() <= 1e-12 * old.abs().max(1.0);
                if still {
                    old
                } else if round.is_finite() {
                    round
                } else {
                    value
                }
            })
            .collect();
        if self.worst(&tidied) <= SOLVED {
            *values = tidied;
        }
    }
}

/// The sketch with coordinates that meet its constraints. Sides, and the places held by `fix`, are those of the
/// coordinates it has. A sketch that is solved already comes back unchanged.
pub fn solve(sketch: &Sketch) -> Result<Sketch, Failure> {
    if let Some(i) = sketch.constraints.iter().position(|k| k.kind.is_none()) {
        return Err(Failure::Unknown(i));
    }
    let system = System::new(sketch);
    let start = system.unknowns.read(sketch);
    match system.meet(&start) {
        Ok(mut values) => {
            system.tidy(&mut values, &start);
            let mut solved = sketch.clone();
            system.unknowns.write(&mut solved, &values);
            if solved.check_sizes().is_empty() { Ok(solved) } else { Err(Failure::Collapsed) }
        }
        Err(values) => {
            let mut names: Vec<usize> = system
                .equations
                .iter()
                .filter(|e| !(e.row(&values).value.abs() <= CONFLICT))
                .filter_map(|e| e.owner)
                .collect();
            names.dedup();
            Err(Failure::Conflicting(names))
        }
    }
}

/// Counts free motion and finds needless constraints, at the coordinates the sketch has. Constraints of unknown types
/// are left out.
pub fn analyse(sketch: &Sketch) -> Analysis {
    let system = System::new(sketch);
    let values = system.unknowns.read(sketch);
    let mut out = Analysis { worst: system.worst(&values), ..Default::default() };
    let mut settled = vec![false; system.unknowns.count];
    // The two equations of a constraint can be in different groups. It is needless when both can go.
    let mut needless: Vec<Option<bool>> = vec![None; sketch.constraints.len()];
    for group in &system.groups {
        let n = group.unknowns.len();
        let rows = system.rows(group, &values);
        let dense = rows
            .iter()
            .map(|row| {
                let mut line = vec![0.0; n];
                row.derivatives().iter().for_each(|&(u, d)| line[system.place[u]] += d);
                line
            })
            .collect();
        let space = row_space(dense);
        out.dof += n - space.basis.len();
        for (i, &u) in group.unknowns.iter().enumerate() {
            // Nothing free moves this unknown when its own direction is within the row space.
            settled[u] = space.basis.iter().map(|b| b[i] * b[i]).sum::<f64>() > 1.0 - 1e-9;
        }
        // The equations of one constraint follow each other.
        let owners: Vec<Option<usize>> = group.equations.iter().map(|&e| system.equations[e].owner).collect();
        let mut i = 0;
        while i < owners.len() {
            let end = i + owners[i..].iter().take_while(|o| **o == owners[i]).count();
            if let Some(owner) = owners[i] {
                let free = removable(&space.relations, &(i..end).collect::<Vec<_>>());
                needless[owner] = Some(free && needless[owner] != Some(false));
            }
            i = end;
        }
    }
    out.redundant = (0..needless.len()).filter(|&i| needless[i] == Some(true)).collect();
    out.settled = sketch
        .entities
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let first = system.unknowns.first[i];
            let own = match e.kind {
                crate::EntityKind::Point { .. } => settled[first] && settled[first + 1],
                crate::EntityKind::Circle { .. } => settled[first],
                _ => true,
            };
            own && e.kind.points().iter().all(|&p| {
                let p = system.unknowns.first[p];
                settled[p] && settled[p + 1]
            })
        })
        .collect();
    out
}

/// The largest residual of one constraint, by its position, at the coordinates the sketch has.
pub fn residual(sketch: &Sketch, constraint: usize) -> f64 {
    let system = System::new(sketch);
    let values = system.unknowns.read(sketch);
    let own = system.equations.iter().filter(|e| e.owner == Some(constraint));
    worst(&own.map(|e| e.row(&values)).collect::<Vec<_>>())
}

/// Moves things about while the constraints hold. Sides and fixed places are those of the start of the drag.
#[derive(Clone, Debug)]
pub struct Drag {
    system: System,
    sketch: Sketch,
}

impl Drag {
    pub fn new(sketch: &Sketch) -> Result<Self, Failure> {
        let sketch = solve(sketch)?;
        Ok(Self { system: System::new(&sketch), sketch })
    }

    /// The sketch as last solved.
    pub fn sketch(&self) -> &Sketch {
        &self.sketch
    }

    /// Brings points, by entity, near to where they should go, and circles near to the radius they should have.
    /// Returns false, and moves nothing, when no solution was found this time.
    pub fn pull(&mut self, points: &[(usize, [f64; 2])], radii: &[(usize, f64)]) -> bool {
        let first = |e: usize| self.system.unknowns.first[e];
        let mut pulls = Vec::new();
        for &(e, [x, y]) in points {
            pulls.extend([Pull { unknown: first(e), to: x }, Pull { unknown: first(e) + 1, to: y }]);
        }
        pulls.extend(radii.iter().map(|&(e, r)| Pull { unknown: first(e), to: r }));
        let before = self.system.unknowns.read(&self.sketch);
        let mut values = before.clone();
        for group in &self.system.groups {
            if pulls.iter().any(|p| group.unknowns.binary_search(&p.unknown).is_ok()) {
                self.system.descend(group, &mut values, &pulls, 40);
                if group.equations.is_empty() {
                    // Nothing holds it, so it gets there exactly.
                    for p in pulls.iter().filter(|p| group.unknowns.binary_search(&p.unknown).is_ok()) {
                        values[p.unknown] = p.to;
                    }
                }
                self.system.descend(group, &mut values, &[], 60);
            }
        }
        self.system.tidy(&mut values, &before);
        if !(self.system.worst(&values) <= SOLVED) {
            return false;
        }
        let mut next = self.sketch.clone();
        self.system.unknowns.write(&mut next, &values);
        let ok = next.check_sizes().is_empty();
        if ok {
            self.sketch = next;
        }
        ok
    }
}
