use crate::scorer::{LengthScorer, Scorer};

pub fn evaluate_rank(text: &str) -> f64 {
    let s = LengthScorer;
    s.score(text) * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evaluate_rank() {
        assert!(evaluate_rank("hello") > 0.0);
    }
}
