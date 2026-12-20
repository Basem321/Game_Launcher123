//! Per-game anti-cheat consent policy. Games matching the shipped
//! `anti_cheat_registry.json` are refused by Lower the Ping! launch helpers
//! and by Guard start unless the owner explicitly opts in per game after
//! acknowledging the warning. Consent is never automatic and can be withdrawn
//! at any time (recovery never needs consent).

use crate::lower_ping_remote_store::{load_remote_from, save_remote_to, GameConsent, RemoteFile};
use radial_core::guard::{exe_stem, AntiCheatProvider, AntiCheatRegistry};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderWarning {
    pub id: String,
    pub name: String,
    pub warning: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameConsentStatus {
    pub key: String,
    pub exe_stem: String,
    pub providers: Vec<ProviderWarning>,
    pub consent_required: bool,
    pub consented: bool,
}

fn valid_input(value: &str, max: usize, required: bool) -> Result<(), String> {
    let trimmed = value.trim();
    if (required && trimmed.is_empty()) || value.len() > max || value.chars().any(char::is_control)
    {
        return Err("game identifier or executable path is invalid".to_owned());
    }
    Ok(())
}

pub fn game_key(unique_id: &str, stem: &str) -> String {
    let id = unique_id.trim();
    if id.is_empty() {
        format!("exe:{stem}")
    } else {
        id.to_owned()
    }
}

fn detect_providers(exe_path: &str, unique_id: &str) -> Vec<AntiCheatProvider> {
    let registry = AntiCheatRegistry::shipped();
    let mut ids = BTreeSet::new();
    if !exe_path.trim().is_empty() {
        for provider in registry.for_game_path(Path::new(exe_path.trim())) {
            ids.insert(provider.id.clone());
        }
        for provider in registry.for_game_identifier(exe_path) {
            ids.insert(provider.id.clone());
        }
        for provider in registry.for_process(exe_path) {
            ids.insert(provider.id.clone());
        }
    }
    if !unique_id.trim().is_empty() {
        for provider in registry.for_game_identifier(unique_id) {
            ids.insert(provider.id.clone());
        }
    }
    registry
        .providers
        .iter()
        .filter(|provider| ids.contains(&provider.id))
        .cloned()
        .collect()
}

fn warnings(providers: &[AntiCheatProvider]) -> Vec<ProviderWarning> {
    providers
        .iter()
        .map(|provider| ProviderWarning {
            id: provider.id.clone(),
            name: provider.name.clone(),
            warning: provider.warning.clone(),
        })
        .collect()
}

fn consent_covers(consent: &GameConsent, provider_ids: &BTreeSet<String>) -> bool {
    consent.acknowledged
        && provider_ids
            .iter()
            .all(|id| consent.providers.iter().any(|stored| stored == id))
}

fn matching_consent(
    file: &RemoteFile,
    key: &str,
    stem: &str,
    provider_ids: &BTreeSet<String>,
) -> bool {
    let direct = file
        .game_consents
        .get(key)
        .is_some_and(|consent| consent_covers(consent, provider_ids));
    direct
        || file
            .game_consents
            .values()
            .any(|consent| consent.exe_stem == stem && consent_covers(consent, provider_ids))
}

pub fn game_status_in(
    data_dir: &Path,
    unique_id: &str,
    exe_path: &str,
) -> Result<GameConsentStatus, String> {
    valid_input(unique_id, 200, false)?;
    valid_input(exe_path, 1024, false)?;
    let stem = exe_stem(exe_path);
    let key = game_key(unique_id, &stem);
    let providers = detect_providers(exe_path, unique_id);
    let provider_ids: BTreeSet<String> = providers.iter().map(|p| p.id.clone()).collect();
    let consented = if provider_ids.is_empty() {
        true
    } else {
        match load_remote_from(data_dir) {
            Ok(file) => matching_consent(&file, &key, &stem, &provider_ids),
            Err(_) => false,
        }
    };
    Ok(GameConsentStatus {
        key,
        exe_stem: stem,
        consent_required: !providers.is_empty(),
        providers: warnings(&providers),
        consented,
    })
}

pub fn set_game_consent_in(
    data_dir: &Path,
    unique_id: &str,
    exe_path: &str,
    allowed: bool,
    acknowledged: bool,
    acknowledged_providers: &[String],
) -> Result<GameConsentStatus, String> {
    valid_input(unique_id, 200, false)?;
    valid_input(exe_path, 1024, true)?;
    let stem = exe_stem(exe_path);
    if stem.is_empty() {
        return Err("game executable name is invalid".to_owned());
    }
    let key = game_key(unique_id, &stem);
    let providers = detect_providers(exe_path, unique_id);
    let detected_ids: BTreeSet<String> = providers.iter().map(|p| p.id.clone()).collect();

    let mut file = load_remote_from(data_dir)?;
    if !allowed {
        // Withdrawal is always available and needs no acknowledgement.
        file.game_consents
            .retain(|k, consent| k != &key && consent.exe_stem != stem);
        save_remote_to(data_dir, &file)?;
        return game_status_in(data_dir, unique_id, exe_path);
    }
    if detected_ids.is_empty() {
        return Err(
            "no registered anti-cheat was detected for this game; consent is not required"
                .to_owned(),
        );
    }
    if !acknowledged {
        return Err(
            "read and acknowledge the anti-cheat warning before opting in for this game".to_owned(),
        );
    }
    let mut shown: Vec<String> = acknowledged_providers
        .iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect();
    shown.sort();
    shown.dedup();
    let expected: Vec<String> = detected_ids.iter().cloned().collect();
    if shown != expected {
        return Err("displayed warning does not match detected anti-cheat providers; reopen Advanced and review the warning again".to_owned());
    }
    file.game_consents.insert(
        key,
        GameConsent {
            exe_stem: stem,
            providers: expected,
            acknowledged: true,
        },
    );
    save_remote_to(data_dir, &file)?;
    game_status_in(data_dir, unique_id, exe_path)
}

/// Returns Err when an anti-cheat provider is detected for this executable
/// and no explicit per-game consent covers every detected provider. A
/// corrupt store fails closed for detected games. The read-only policy lives
/// in `radial-core` so the launcher, Guard agent, and Guard service agree.
pub fn consent_refusal_for_exe_in(data_dir: &Path, exe: &str) -> Result<(), String> {
    radial_core::guard::consent_refusal_for_exe_in(data_dir, exe)
}

pub fn guard_refusal_for_exe(exe_hint: &str) -> Result<(), String> {
    consent_refusal_for_exe_in(&crate::launcher_settings::data_dir(), exe_hint)
}

pub fn lower_ping_refusal_for_exe(exe_hint: &str) -> Result<(), String> {
    consent_refusal_for_exe_in(&crate::launcher_settings::data_dir(), exe_hint)
}

#[cfg(test)]
#[path = "lower_ping_consent_tests.rs"]
mod tests;
