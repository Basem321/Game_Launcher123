# Releasing Radial Launcher

Releases are produced by `.github/workflows/release.yml` on version tags
(`v*`) or by manually dispatching the workflow with an existing tag. Releases
are **free local builds**: there is no paid code-signing certificate, no VPS,
no hosted traffic proxy, and no paid service. The optional media metadata
Worker (`proxy/`, `docs/PROXY.md`) runs on the Cloudflare free plan; its public
URL can be baked with `build.ps1 -MediaProxyUrl <url>` and the build works
keyless without it.

## Versioning

- The single source of truth for the application version is the `version`
  field in `crates/launcher-ui/Cargo.toml`. `build.ps1` reads it and passes
  `/DAppVersion=<version>` to Inno Setup.
- Tag the release `v<version>` (for example `v0.1.0`). The release job
  refuses tags that do not start with `v`.
- Do not hand-edit installer version strings or commit generated installers.

## Local build

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

`build.ps1` builds the workspace in release mode with `--locked`, stages the
four executables (`launcher-ui.exe`, `guard-service.exe`, `guard-cli.exe`,
`guard-agent.exe`) in `dist\stage\`, and compiles `dist\Setup.exe` when Inno
Setup 6 (`ISCC.exe`) is installed. If Inno Setup is missing the script warns
and leaves only the staged binaries; CI installs Inno Setup and fails the job
if `dist\Setup.exe` is absent. No DLL or helper binary is downloaded or staged.

## What the release workflow does

1. Checks out the tagged commit and runs the same format, clippy, and
   release-test gates as CI.
2. Installs Inno Setup 6 and runs `build.ps1` with `RADIAL_DISTRIBUTION=1`,
   which first runs `tools/check-distribution-secrets.ps1` (fails if
   developer API keys are embedded in `crates/media/src/Secrets.rs`) and
   `tools/check-committed-secrets.mjs` (fails if a key-like string is
   committed anywhere in the repository).
3. Verifies every required artifact exists (`Setup.exe`, `launcher-ui.exe`,
   `guard-service.exe`, `guard-cli.exe`, `guard-agent.exe`).
4. Writes `dist\SHA256SUMS.txt` containing the lowercase SHA-256 of
   `Setup.exe`. The installer is intentionally unsigned (no paid certificate).
5. Optionally builds and signs `dist\update_manifest.json` with the free local
   `release-sign` crate when the `RADIAL_UPDATE_SIGNING_KEY` secret is
   configured; the manifest is attached to the release so the launcher's
   check-only auto-update can verify it. Without the secret this step is
   skipped with a log line and no manifest is published.
6. Publishes `Setup.exe`, `SHA256SUMS.txt` (and the manifest when present) to
   the GitHub Release for that tag.

## Optional free Ed25519 update signing

Auto-update metadata (see `docs/AUTO_UPDATE_DESIGN.md` and
`docs/LIVE_CHECKLIST.md`) is verified with an Ed25519 public key pinned in
`assets/data/update_pubkey.txt`. That file ships with a `REPLACE_ME`
placeholder and auto-update refuses to run until the owner generates a keypair
locally with the free `crates/release-sign` tool, commits the public half, and
stores the private half as the `RADIAL_UPDATE_SIGNING_KEY` repository secret.
The private key is read only from that environment variable, is never printed
or written by the tool, and the release workflow does not create or rotate it.
There is no paid certificate or external signing service involved.

## Supply-chain gates

CI runs `cargo audit` and `cargo deny check --all-features` on every push and
pull request. `deny.toml` denies unknown registries and unapproved licenses;
advisory ignores are intentionally empty. The only historical `cargo audit`
warning for the unmaintained `chrono` 0.4.45 entry is not reachable in any
resolved feature graph (`cargo tree -i chrono --target all -e features` prints
nothing) and is not ignored.

## Post-release checks

- Download `Setup.exe` and `SHA256SUMS.txt` from the release page and verify
  the hash.
- Install on a clean Windows VM without an elevated developer shell.
- Complete the owner-run checks in `docs/LIVE_CHECKLIST.md`. Automated tests
  never launch real games, use real accounts, or claim live ping improvement.
