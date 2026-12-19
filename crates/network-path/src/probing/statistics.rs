//! Small EWMA estimator (alpha 0.2) used only for configured path probes.

#[derive(Debug, Clone, Default)]
pub struct Ewma {
    value: Option<f64>,
}

impl Ewma {
    pub fn push(&mut self, sample: f64) {
        if !sample.is_finite() || sample < 0.0 {
            return;
        }
        self.value = Some(match self.value {
            Some(previous) => previous + 0.2 * (sample - previous),
            None => sample,
        });
    }

    pub fn value(&self) -> Option<f64> {
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ewma_smooths_and_rejects_non_finite_values() {
        let mut ewma = Ewma::default();
        ewma.push(10.0);
        ewma.push(20.0);
        assert_eq!(ewma.value(), Some(12.0));
        ewma.push(f64::NAN);
        assert_eq!(ewma.value(), Some(12.0));
    }
}
