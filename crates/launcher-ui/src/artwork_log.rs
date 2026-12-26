//! Serialized card-artwork pipeline log (`logs/card_artwork.log`).
//! Records every candidate tried and why it was accepted or rejected
//! (HTTP status, timeout/network, decode failure, byte size, dimensions, ratio).

use radial_media::cache::append_serialized_log;
use radial_media::time::{format_iso_utc_ms, Clock, SystemClock};
use std::path::Path;

pub(crate) fn log_candidate(
    artwork_dir: &Path,
    stem: &str,
    tier: u8,
    provider: &str,
    url: &str,
    outcome: &str,
) {
    let data_root = artwork_dir.parent().unwrap_or(artwork_dir);
    let log_file = data_root.join("logs").join("card_artwork.log");
    let ts = format_iso_utc_ms(SystemClock.now_unix_ms());
    let clean_url = crate::artwork_poster_sources::redacted_url(url);
    let target = if clean_url.is_empty() {
        "(local)"
    } else {
        clean_url.as_str()
    };
    let line = format!("[{ts}] [{stem}] tier={tier} provider={provider} url={target} => {outcome}");
    append_serialized_log(&log_file, &line);
}
