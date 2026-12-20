# Auto-Update Design

Status: **BUILT / AUTO-TESTED** (backend commands, verification, staging,
release workflow step, and signing tool). Owner key generation and the
end-to-end live run are **BLOCKED-OWNER / LIVE-PENDING** (see
`docs/LIVE_CHECKLIST.md`).

## Model

- `auto_update.json` (in the launcher data dir) holds `auto_update_check`
  (default `false`). Check-only by default.
- Manifest: `https://github.com/Basem321/Game_Launcher123/releases/latest/download/update_manifest.json`,
  fetched over HTTPS, max 64 KB, schema 1:
  `schema, version, tag, installer_url, sha256, notes, signature`.
- Signature: Ed25519 over canonical bytes
  `v1\n{schema}\n{version}\n{tag}\n{installer_url}\n{sha256}\n{notes}`
  against the public key in `assets/data/update_pubkey.txt`. The shipped value
  `REPLACE_ME` is rejected, so auto-update refuses to run until the owner
  generates a key. Wrong keys, tampered bodies/signatures, non-lowercase or
  malformed hashes, non-repository installer URLs, and same/older versions
  (downgrade) are rejected.
- Installer: HTTPS only, max 250 MB, URL must start with
  `https://github.com/Basem321/Game_Launcher123/releases/download/`, and its
  SHA-256 must match the signed manifest.
- Staging: requires explicit user confirmation (`confirmed: true`); writes
  `updates/current/Setup.exe` only after verification, keeps the previous
  installer in `updates/previous/Setup.exe`, and writes `updates/staged.json`
  with `installed: false`. Nothing is ever installed or executed silently.
- Rollback: `auto_update_rollback` copies `updates/previous/Setup.exe` over
  `updates/current/Setup.exe`; it never executes anything.
- Commands: `auto_update_status`, `auto_update_check_now`,
  `auto_update_stage_update(confirmed)`, `auto_update_rollback`.
- Signing tool: `crates/release-sign` reads the private key only from
  `RADIAL_UPDATE_SIGNING_KEY` (base64url, 32-byte seed or 64-byte keypair),
  never prints or writes it, and supports `pubkey` and `sign <manifest.json>`.
- Release workflow: when `RADIAL_UPDATE_SIGNING_KEY` is configured it builds
  and signs `dist/update_manifest.json` and attaches it to the GitHub Release;
  otherwise the step logs that it was skipped.

## Open owner items

- Generate the keypair, store the private half as the repository secret, and
  commit the public half to `assets/data/update_pubkey.txt`.
- The commands are registered and allowlisted, but the current UI does not
  call them yet (no Settings surface); adding one is optional follow-up work.
