//! Authenticated remote relay handshake, blocking client, measurement, and
//! direct/relay path selection. No OS driver, interception, or admin action.

pub mod client_io;
pub mod handshake;
pub mod identity;
pub mod keys;
pub mod measure;
pub mod selector;
pub mod session;

pub use handshake::{
    build_request, complete_response, parse_request, validate_clock, AcceptedRequest,
    ClientHandshakeState, ParsedRequest, MAX_HANDSHAKE_SKEW_MS, REQUEST_BYTES, RESPONSE_BYTES,
};
pub use identity::{ClientIdentity, ServerIdentity, SessionKeys};
pub use keys::{
    decode_key, encode_key, fingerprint, RelayLink, LINK_SCHEME, MAX_HOST_CHARS, MAX_KEY_CHARS,
};
pub use measure::{
    compute_stats, measure_direct_vs_relay, LatencyStats, MeasureConfig, MeasureReport,
    MAX_SAMPLES_PER_PATH, MEASURE_NOTE, MIN_SAMPLES_PER_PATH,
};
pub use selector::{ActivePath, DualPathSelector, DIRECT_PATH_ID, RELAY_PATH_ID};
pub use session::RemoteClient;
