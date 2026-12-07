use serde::{Deserialize, Serialize};

/// The eight validation levels. Each one answers a different question, so a
/// migration is never "complete" because one of them passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Compile,
    StaticAnalysis,
    UnitTests,
    IntegrationTests,
    Functional,
    Security,
    BehaviourEquivalence,
    ApiCompatibility,
}

impl Level {
    pub const ALL: [Level; 8] = [
        Level::Compile,
        Level::StaticAnalysis,
        Level::UnitTests,
        Level::IntegrationTests,
        Level::Functional,
        Level::Security,
        Level::BehaviourEquivalence,
        Level::ApiCompatibility,
    ];

    pub fn number(self) -> i64 {
        match self {
            Level::Compile => 1,
            Level::StaticAnalysis => 2,
            Level::UnitTests => 3,
            Level::IntegrationTests => 4,
            Level::Functional => 5,
            Level::Security => 6,
            Level::BehaviourEquivalence => 7,
            Level::ApiCompatibility => 8,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Compile => "compilation",
            Level::StaticAnalysis => "static analysis",
            Level::UnitTests => "unit tests",
            Level::IntegrationTests => "integration tests",
            Level::Functional => "functional tests",
            Level::Security => "security",
            Level::BehaviourEquivalence => "behaviour equivalence",
            Level::ApiCompatibility => "API compatibility",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_one_to_eight() {
        for (index, level) in Level::ALL.iter().enumerate() {
            assert_eq!(level.number(), index as i64 + 1);
        }
    }
}
