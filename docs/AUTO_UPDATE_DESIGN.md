# Auto-Update Design (Deferred Pending Owner Approval)

Status: **NOT IMPLEMENTED** (per `FINAL_PLAN.md` D10 and owner approval gate).

## Proposed Architecture
1. **Release Channels:** `stable` (default) and `beta` (opt-in in `features.json`).
2. **Manifest & Verification:**
   - Fetch signed manifest JSON over HTTPS (`version`, `sha256`, `url`, `min_os`, `signature`).
   - Verify Ed25519 signature against a pinned public key compiled into `launcher-ui`.
   - Verify SHA-256 of the downloaded archive/installer before staging.
3. **Atomic Staging & Rollback:**
   - Stage new binaries in `%LOCALAPPDATA%\RadialLauncher\staging\<version>\` (never overwrite running binaries directly).
   - If `RadialGuard` service is active, refuse update while a Guard session is active (`journal.json` present).
   - Keep the previous version in `previous\` for one-click or automatic rollback if the new binary fails its startup health check.
4. **Open Questions for Owner:**
   - Hosting/signing key management (GitHub Releases + minisign/Ed25519).
   - Whether `RadialGuard` service updates trigger an explicit UAC prompt via `installer/install.ps1` or stay manual.
