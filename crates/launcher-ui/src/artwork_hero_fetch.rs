//! Network fetchers for wide hero artwork (Steam store media via the shared
//! Steam request queue + throttled validated image download).

const STORE_URL: &str = "https://store.steampowered.com/api/appdetails";

pub(super) fn fetch_store_real(app_id: &str) -> Option<String> {
    let numeric = app_id
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0 && *n != 480)?;
    let url = format!("{STORE_URL}?appids={numeric}&filters=screenshots,basic&l=english&cc=US");
    let transport = radial_media::models::UreqTransport;
    let sleep = |ms: i64| {
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms as u64));
        }
    };
    let resp = radial_media::steam_queue::SteamRequestQueue::global()
        .get(&url, &transport, &radial_media::time::SystemClock, &sleep)
        .ok()?;
    (resp.status == 200).then_some(resp.body)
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
