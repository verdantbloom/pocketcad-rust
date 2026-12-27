//! The little dense linear algebra the solver needs.

/// Solves (A + damping * I) x = b in place of `b`, for a symmetric A given by its lower triangle, row after row in a
/// full n * n array. False when the matrix is not positive definite.
pub fn solve_damped(a: &[f64], damping: f64, b: &mut [f64], work: &mut Vec<f64>) -> bool {
    let n = b.len();
    work.clear();
    work.extend_from_slice(a);
    let l = work;
    for i in 0..n {
        let (above, row) = l.split_at_mut(i * n);
        row[i] += damping;
        for j in 0..i {
            let other = &above[j * n..j * n + j + 1];
            let sum: f64 = row[..j].iter().zip(other).map(|(x, y)| x * y).sum();
            row[j] = (row[j] - sum) / other[j];
        }
        let left = row[i] - row[..i].iter().map(|x| x * x).sum::<f64>();
        // Written so that NaN fails.
        if !(left > 0.0) {
            return false;
        }
        row[i] = left.sqrt();
        b[i] = (b[i] - row[..i].iter().zip(&*b).map(|(x, y)| x * y).sum::<f64>()) / row[i];
    }
    for i in (0..n).rev() {
        b[i] /= l[i * n + i];
        let x = b[i];
        for (y, c) in b[..i].iter_mut().zip(&l[i * n..]) {
            *y -= x * c;
        }
    }
    true
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn remove(from: &mut [f64], unit: &[f64]) -> f64 {
    let along = dot(from, unit);
    for (x, u) in from.iter_mut().zip(unit) {
        *x -= along * u;
    }
    along
}

/// Row space of a matrix whose rows are scaled to length 1 first.
pub struct RowSpace {
    /// Orthogonal unit vectors. Their number is the rank.
    pub basis: Vec<Vec<f64>>,
    /// One combination of the rows that gives zero for each row beyond the rank: its factors by row.
    pub relations: Vec<Vec<f64>>,
}

/// Rows shorter than this count as zero.
const ZERO_ROW: f64 = 1e-12;
/// Pivots up to this size do not count toward the rank.
const PIVOT: f64 = 1e-6;

/// Takes out the longest row again and again. What is left when all are short depends on the rows taken out.
pub fn row_space(mut rows: Vec<Vec<f64>>) -> RowSpace {
    let count = rows.len();
    for row in &mut rows {
        let size = dot(row, row).sqrt();
        let scale = if size < ZERO_ROW { 0.0 } else { 1.0 / size };
        row.iter_mut().for_each(|x| *x *= scale);
    }
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut pivots: Vec<usize> = Vec::new();
    // parts[i][k] is how much of basis vector k is in row i.
    let mut parts: Vec<Vec<f64>> = vec![Vec::new(); count];
    let mut left: Vec<usize> = (0..count).collect();
    while let Some((size, place)) = left
        .iter()
        .enumerate()
        .map(|(place, &i)| (dot(&rows[i], &rows[i]).sqrt(), place))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(size, _)| *size > PIVOT)
    {
        let pivot = left.swap_remove(place);
        let mut unit = std::mem::take(&mut rows[pivot]);
        unit.iter_mut().for_each(|x| *x /= size);
        // Taking the earlier vectors out again removes rounding.
        for earlier in &basis {
            remove(&mut unit, earlier);
        }
        let again = dot(&unit, &unit).sqrt();
        unit.iter_mut().for_each(|x| *x /= again);
        parts[pivot].push(size);
        for &i in &left {
            let along = remove(&mut rows[i], &unit);
            parts[i].push(along);
        }
        basis.push(unit);
        pivots.push(pivot);
    }
    let relations = left
        .iter()
        .map(|&i| {
            // Row i is the sum of parts[i][k] * basis[k]. Written with the pivot rows instead, from the last back.
            let mut rest = parts[i].clone();
            let mut factors = vec![0.0; count];
            factors[i] = -1.0;
            for k in (0..pivots.len()).rev() {
                let own = &parts[pivots[k]];
                let f = rest[k] / own[k];
                factors[pivots[k]] = f;
                for (r, o) in rest.iter_mut().zip(&own[..k]) {
                    *r -= f * o;
                }
            }
            factors
        })
        .collect();
    RowSpace { basis, relations }
}

/// Can all of these rows be left out without lowering the rank? They can when the relations, seen on these rows
/// only, are independent.
pub fn removable(relations: &[Vec<f64>], rows: &[usize]) -> bool {
    let seen: Vec<Vec<f64>> = rows.iter().map(|&r| relations.iter().map(|f| f[r]).collect()).collect();
    match &seen[..] {
        [] => false,
        [one] => dot(one, one).sqrt() > PIVOT,
        [one, two] => {
            let (a, b, c) = (dot(one, one), dot(one, two), dot(two, two));
            // The smaller singular value of the two rows.
            let small = (a + c) / 2.0 - ((a - c) / 2.0).hypot(b);
            small > PIVOT * PIVOT && small > 1e-14 * (a + c)
        }
        _ => unreachable!("no constraint has more than two equations"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_system_is_solved() {
        // Lower triangle of [[4, 2], [2, 3]].
        let mut b = [10.0, 9.0];
        assert!(solve_damped(&[4.0, 0.0, 2.0, 3.0], 0.0, &mut b, &mut Vec::new()));
        assert!((b[0] - 1.5).abs() < 1e-14 && (b[1] - 2.0).abs() < 1e-14, "{b:?}");
        assert!(!solve_damped(&[1.0, 0.0, 1.0, 1.0], 0.0, &mut [1.0, 1.0], &mut Vec::new()));
    }

    #[test]
    fn relations_give_zero_and_name_the_rows_that_can_go() {
        let rows = vec![
            vec![1.0, 0.0, 0.0],
            vec![0.0, 2.0, 0.0],
            vec![3.0, 3.0, 0.0],
            vec![0.0, 0.0, 1.0],
            vec![0.0; 3],
        ];
        let space = row_space(rows.clone());
        assert_eq!((space.basis.len(), space.relations.len()), (3, 2));
        for f in &space.relations {
            for k in 0..3 {
                let sum: f64 = rows.iter().zip(f).map(|(r, f)| f * r[k] / dot(r, r).sqrt().max(1e-300)).sum();
                assert!(sum.abs() < 1e-12);
            }
        }
        let alone: Vec<bool> = (0..5).map(|r| removable(&space.relations, &[r])).collect();
        assert_eq!(alone, [true, true, true, false, true]);
        assert!(!removable(&space.relations, &[0, 1]));
        assert!(removable(&space.relations, &[0, 4]));
    }
}
