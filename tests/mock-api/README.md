# Mock Media API (test-only)

Safe local stand-in for the media **proxy** leg of the pipeline
(`crates/media/src/sources/proxy.rs`): `GET /resolve?name=…&candidates=…`
with optional `X-Radial-Token`, returning `MediaResult` JSON (PascalCase,
see `crates/media/src/models.rs`). Python 3 standard library only — no
dependencies, no real provider keys, no production endpoints.

## Run

```powershell
py -3.13 tests\mock-api\mock_media_api.py --port 8791
# optional token gate:
$env:RADIAL_MOCK_TOKEN = "test-token"; py -3.13 tests\mock-api\mock_media_api.py
```

Point the launcher's media proxy URL at `http://127.0.0.1:8791`
(Settings UI, or the disposable-profile `settings.json` in E2E runs), then
use a game named `mock:<scenario>` (or `?scenario=<name>`) to select a case.

## Scenario matrix

| Scenario | Behavior | Exercises |
|---|---|---|
| `ok` (default) | 200 valid MediaResult, 1×1 PNG hero | happy path |
| `unauthorized` | 401 | auth failure classification |
| `rate_limited` | 429 + `Retry-After: 2` | backoff/failure cache |
| `server_error` | 500 | server-failure classification |
| `timeout` | sleeps 35 s (`RADIAL_MOCK_TIMEOUT_SECS`) | 10 s read timeout path |
| `invalid_json` | 200, malformed body | parse-failure → NotFound |
| `missing_fields` | 200 `{}` | empty-media rejection |
| `empty_media` | 200, no image/video | empty-media rejection |
| `bad_image_url` | 200, hero URL unreachable | artwork download fallback |
| `corrupt_image` | 200, hero serves non-image bytes | corrupt-artwork fallback |
| `missing_video` | 200, no video ids/url | video panel empty state |
| `delayed` | sleeps 3 s (`RADIAL_MOCK_DELAY_SECS`) | overlap/cancellation when selection changes mid-flight |
| `not_found` | 404 | no-match path |

`GET /health` → `{"status":"ok"}`. `GET /img/ok.png` / `/img/corrupt` serve
fixture bytes for direct artwork-download tests.

## Scope limits (honest)

- The **E2E** flow exercises the **proxy leg** through this server; Steam/
  IGDB/SteamGridDB/Wikipedia are not routed through this Python mock by the
  packaged launcher. Production builds still use their official HTTPS URLs:
  `ProviderEndpoints::default()` is the only production constructor, and
  `ProviderEndpoints::for_mock_base` / `MediaResolver::with_endpoints` are
  `#[cfg(test)]`-only. Rust integration tests (`api_client_tests.rs`,
  `api_client_resolver_tests.rs`) use their own in-process loopback HTTP server to drive the real provider
  clients (`UreqTransport`), resolver, and range cache against controlled
  responses, including cross-game response isolation. The test-only
  endpoint injection is not exposed to settings, environment variables,
  frontend IPC, CSP, or ACLs.
- Cancellation / out-of-order / selected-game-change-during-request are
  client-side behaviors: exercise them via `delayed` + rapid navigation
  (see `tests/e2e/specs/app.spec.js`) and unit tests with delayed fake
  transports; the mock alone cannot assert them.
- Never point real credentials at this server; it is a loopback test tool.
