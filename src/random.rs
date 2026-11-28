//! Random numbers beyond what `fastrand` offers.

/// A random number from the standard normal distribution (mean 0, standard deviation 1), using the
/// Box-Muller transform: two uniform random numbers in, one normal one out. Scale it by the spread
/// you want: mostly small values, now and then a big one.
pub fn standard_normal() -> f32 {
    // `1 - f32()` lies in (0, 1], so the logarithm never sees zero.
    let uniform_a = 1.0 - fastrand::f32();
    let uniform_b = fastrand::f32();
    (-2.0 * uniform_a.ln()).sqrt() * (std::f32::consts::TAU * uniform_b).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_normal_has_mean_zero_and_spread_one() {
        let samples: Vec<f32> = (0..100_000).map(|_| standard_normal()).collect();
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let variance =
            samples.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / samples.len() as f32;

        assert!(mean.abs() < 0.02, "mean {mean}");
        assert!(
            (variance.sqrt() - 1.0).abs() < 0.02,
            "standard deviation {}",
            variance.sqrt()
        );
    }
}
