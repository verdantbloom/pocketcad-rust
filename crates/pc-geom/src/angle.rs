/// Sine in degrees, exact at multiples of 90. `PI.sin()` is not 0, and that error would leave quarter
/// turns slightly off axis.
pub fn sin_deg(degrees: f64) -> f64 {
    let d = degrees.rem_euclid(360.0);
    if d % 90.0 == 0.0 {
        return [0.0, 1.0, 0.0, -1.0][(d / 90.0) as usize % 4];
    }
    d.to_radians().sin()
}

/// Cosine in degrees, exact at multiples of 90.
pub fn cos_deg(degrees: f64) -> f64 {
    let d = degrees.rem_euclid(360.0);
    if d % 90.0 == 0.0 {
        return [1.0, 0.0, -1.0, 0.0][(d / 90.0) as usize % 4];
    }
    d.to_radians().cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_turns_are_exact() {
        for (d, s, c) in [
            (0.0, 0.0, 1.0),
            (90.0, 1.0, 0.0),
            (180.0, 0.0, -1.0),
            (270.0, -1.0, 0.0),
            (-90.0, -1.0, 0.0),
            (360.0, 0.0, 1.0),
            // Rounds to exactly 360 when wrapped into 0..360.
            (-1e-300, 0.0, 1.0),
        ] {
            assert_eq!((sin_deg(d), cos_deg(d)), (s, c), "{d} degrees");
        }
        assert!((sin_deg(30.0) - 0.5).abs() < 1e-15);
        assert!((cos_deg(-60.0) - 0.5).abs() < 1e-15);
    }
}
