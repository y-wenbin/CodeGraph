pub trait Scorer {
    fn score(&self, input: &str) -> f64;
}

pub struct LengthScorer;

impl Scorer for LengthScorer {
    fn score(&self, input: &str) -> f64 {
        input.len() as f64
    }
}
