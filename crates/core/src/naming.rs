//! Name cleaning, normalization, and identity gating matching C# `Core/Naming`.

mod candidate;
mod cleaner;
mod identity_gate;
mod normalizer;
mod title_sanity;

pub use candidate::{NameCandidate, NameCandidateGenerator};
pub use cleaner::NameCleaner;
pub use identity_gate::GameIdentityGate;
pub use normalizer::NameNormalizer;
pub use title_sanity::TitleSanity;
