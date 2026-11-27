//! Name cleaning, normalization, and identity gating matching C# `Core/Naming`.

mod cleaner;
mod identity_gate;
mod normalizer;

pub use cleaner::NameCleaner;
pub use identity_gate::GameIdentityGate;
pub use normalizer::NameNormalizer;
