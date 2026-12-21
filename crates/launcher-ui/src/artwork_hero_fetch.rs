//! Network fetchers for wide hero artwork (Steam store media + throttled
//! validated image download). Split from `artwork_hero.rs` for line limits.

use std::io::Read;

const STORE_URL: &str = "https://store.steampowered.com/api/appdetails";
const MAX_STORE_BYTES: u64 = 1024 * 1024;

pub(super) fn fetch_store_real(app_id: &str) -> Option<String> {
    let numeric = app_id
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0 && *n != 480)?;
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout(std::time::Duration::from_secs(8))
            .build()
    });
    let url = format!("{STORE_URL}?appids={numeric}&filters=screenshots,basic&l=english&cc=US");
    let response = agent
        .get(&url)
        .set("User-Agent", "RadialLauncher")
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let mut raw = String::new();
    response
        .into_reader()
        .take(MAX_STORE_BYTES)
        .read_to_string(&mut raw)
        .ok()?;
    Some(raw)
}

pub(super) fn throttle_hero_fetch() {
    static LIMITER: std::sync::OnceLock<std::sync::Mutex<crate::artwork_queue::RateLimiter>> =
        std::sync::OnceLock::new();
    let limiter =
        LIMITER.get_or_init(|| std::sync::Mutex::new(crate::artwork_queue::RateLimiter::new(200)));
    let wait_ms = limiter
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .reserve(super::now_ms());
    if wait_ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms.min(2000)));
    }
}
