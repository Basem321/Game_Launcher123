//! Name cleaning, normalization, and identity gating for the naming pipeline.

mod candidate;
mod cleaner;
mod companion;
mod identity_gate;
mod normalizer;
mod self_app;
mod title_match;
mod title_sanity;

pub use candidate::{NameCandidate, NameCandidateGenerator};
pub use cleaner::NameCleaner;
pub use companion::{
    classify_companion_in_library, demo_base_candidate_title, has_companion_word,
    online_base_candidates, strict_title_equal, title_companion_match, title_tokens,
    CompanionEntry, LibraryCompanionMatch,
};
pub use identity_gate::GameIdentityGate;
pub use normalizer::NameNormalizer;
pub use self_app::{
    is_own_app_name, is_own_exe_name, is_own_install_dir, is_own_launcher_entry, OWN_EXE_NAMES,
};
pub use title_match::{joined_search_form, normalize_compact, titles_match_full};
pub use title_sanity::TitleSanity;
