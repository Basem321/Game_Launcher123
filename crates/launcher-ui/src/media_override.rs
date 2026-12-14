//! Fix Match persistence + positive-artwork-association
//! invalidation (split out of `media_resolve` for line limits).

use std::path::Path;

/// Persist a Fix Match entry and invalidate the positive artwork
/// association ONLY when the effective match actually changed.
/// Takes an explicit profile root so the invalidation ordering is
/// testable without mutating process-global environment state.
pub(super) fn persist_override(
    root: &Path,
    unique_id: &str,
    title: &str,
    provider: &str,
    match_id: &str,
    on_match_changed: &dyn Fn(),
) -> Result<bool, String> {
    let path = root.join("overrides.json");
    let cache_key = unique_id.trim();
    let stem = crate::artwork_commands::cache_stem(cache_key);
    // Hold the same per-stem lock the artwork resolver uses: Fix
    // Match must be atomic with sidecar invalidation, so an old
    // in-flight download cannot write a stale association after
    // the new match is persisted.
    let association_lock = crate::artwork_commands::artwork_stem_lock(&stem);
    let _association_guard = association_lock
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let old_match_key = crate::artwork_commands::override_artwork_match_in(root, cache_key);
    let provider_key = match provider {
        "steamgriddb" | "sgdb" => "sgdb",
        other => other,
    };
    let new_match_key = format!("{provider_key}:{match_id}");
    // BUG-090: locked atomic update; corrupt overrides are preserved and
    // refused instead of being reset (which lost every Fix-Match entry).
    let title_owned = title.trim().to_owned();
    let provider_owned = provider.to_owned();
    let match_owned = match_id.to_owned();
    let uid_owned = unique_id.to_owned();
    crate::json_store::update_json_object(&path, |overrides| {
        let entry = overrides
            .entry(uid_owned.clone())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(old_app_id) = entry.as_str().map(str::to_owned) {
            *entry = serde_json::json!({ "AppId": old_app_id });
        }
        let object = entry
            .as_object_mut()
            .ok_or_else(|| "override entry must be an object or legacy app ID".to_owned())?;
        object.insert("DisplayName".to_owned(), serde_json::json!(title_owned));
        // Exactly one provider identity remains, so the resolver and
        // the artwork match key can never disagree about which game
        // the user picked.
        match provider_owned.as_str() {
            "steam" => {
                object.insert("AppId".to_owned(), serde_json::json!(match_owned));
                object.remove("IgdbGameId");
                object.remove("SteamGridDbGameId");
            }
            "igdb" => {
                object.insert("IgdbGameId".to_owned(), serde_json::json!(match_owned));
                object.remove("AppId");
                object.remove("SteamGridDbGameId");
            }
            "steamgriddb" | "sgdb" => {
                object.insert(
                    "SteamGridDbGameId".to_owned(),
                    serde_json::json!(match_owned),
                );
                object.remove("AppId");
                object.remove("IgdbGameId");
            }
            _ => unreachable!(),
        }
        Ok(())
    })?;
    // Only a REAL match change invalidates the positive artwork
    // association. Originals stay on disk (content-addressed) and
    // can never shadow the new source.
    let changed = old_match_key.as_deref() != Some(new_match_key.as_str());
    if changed {
        crate::artwork_commands::invalidate_card_artwork_association(&root.join("artwork"), &stem);
        // Drop resolver caches for this game while still holding the
        // stem lock: an in-flight resolution for this stem has
        // already finished (we waited on the lock), so this clear
        // cannot be overwritten by a stale old-match cache write.
        on_match_changed();
    }
    Ok(changed)
}
