use serde::{Deserialize, Serialize};

use crate::types::Usage;

/// Prices are per one million tokens, in US dollars.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub input_per_million: f64,
    pub output_per_million: f64,
}

impl Price {
    pub const ZERO: Price = Price {
        input_per_million: 0.0,
        output_per_million: 0.0,
    };

    pub fn new(input_per_million: f64, output_per_million: f64) -> Self {
        Self {
            input_per_million,
            output_per_million,
        }
    }
}

pub fn estimate_cost(usage: &Usage, price: &Price) -> f64 {
    let input = (usage.input_tokens.max(0) as f64 / 1_000_000.0) * price.input_per_million;
    let output = (usage.output_tokens.max(0) as f64 / 1_000_000.0) * price.output_per_million;
    input + output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_from_token_counts() {
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 500_000,
        };
        let price = Price::new(3.0, 15.0);
        assert!((estimate_cost(&usage, &price) - 10.5).abs() < f64::EPSILON);
    }

    #[test]
    fn free_models_cost_nothing() {
        let usage = Usage {
            input_tokens: 10_000,
            output_tokens: 10_000,
        };
        assert_eq!(estimate_cost(&usage, &Price::ZERO), 0.0);
    }

    #[test]
    fn negative_tokens_are_clamped() {
        let usage = Usage {
            input_tokens: -5,
            output_tokens: -5,
        };
        assert_eq!(estimate_cost(&usage, &Price::new(1.0, 1.0)), 0.0);
    }
}
