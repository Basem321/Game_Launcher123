# Relay setup (VPS deployment and launcher enrollment)

`radial-relay` is the standalone server for Radial Launcher's experimental
**Lower the Ping!** remote UDP relay. It authenticates every client with
X25519 + XChaCha20-Poly1305 handshakes, forwards only to allowlisted
destinations, and never performs DNS resolution or system changes.

> This guide covers building, configuring and enrolling the relay. Running it
> on a real VPS and measuring game traffic are owner actions that remain
> **LIVE-PENDING / BLOCKED-OWNER** until performed and recorded.
> No ping improvement is claimed until `lower_ping_results.json` contains owner-run measurements.

## 1. What the relay does and does not do

- Listens on one UDP port (default `41820`), binds `0.0.0.0:41820` or a
  specific public address, and forwards authenticated `RNP1` datagrams to
  allowlisted destination CIDRs/ports from a per-session UDP socket.
- Never opens game processes, installs drivers, changes routes, DNS,
  firewall, adapters, or proxies, and never acts as a DNS resolver.
- Rejects unknown clients, stale/replayed handshakes, and blocked
  destinations silently. Private, loopback, link-local, multicast, CGNAT,
  broadcast and metadata ranges are blocked unless
  `allow_private_destinations = true` is explicitly configured.
- Supports one optional previous server key (`relay_key.previous.txt`) for
  graceful client key rotation.

## 2. Build locally (any OS)

```powershell
cargo build --release -p radial-relay
cargo test --release -p radial-relay
```

The binary is `target/release/radial-relay` (`radial-relay.exe` on Windows).

## 3. Generate the relay identity

Run on the VPS or locally before copying files (never commit these files):

```bash
mkdir -p /var/lib/radial-relay
/usr/local/bin/radial-relay keygen \
  --out-dir /var/lib/radial-relay \
  --host relay.example.com \
  --port 41820
```

`keygen` refuses to overwrite an existing `relay_key.txt`, writes the key
with owner-only permissions (0600 on Unix), and prints the public key,
fingerprint and a `radial-relay://...` link. The link contains only the
public key and endpoint — still treat the exact link as a user-supplied
value and verify the fingerprint out-of-band.

Files in the data directory:

| File | Purpose | Secret? |
|---|---|---|
| `relay_key.txt` | Relay X25519 static secret | **Yes — never share** |
| `relay_key.previous.txt` | Optional previous relay secret during rotation | **Yes — remove after rotation** |
| `relay.toml` | Limits, listen address, public endpoint, destination allowlists | No |
| `authorized_clients.toml` | Authorized launcher public keys | No |

## 4. Enroll launcher clients

1. In Radial Launcher, Advanced → Lower the Ping! relay setup creates the
   local client identity (its secret is DPAPI-protected in a separate new
   file) and displays the **client public key**.
2. Add that public key on the relay:

```bash
/usr/local/bin/radial-relay add-client \
  --data-dir /var/lib/radial-relay \
  --name owner-pc \
  --public-key <CLIENT_PUBLIC_KEY_BASE64URL>
```

3. Verify configuration (prints only public key/fingerprint/counts):

```bash
/usr/local/bin/radial-relay check --data-dir /var/lib/radial-relay
/usr/local/bin/radial-relay link --data-dir /var/lib/radial-relay
```

4. In the launcher, import the `radial-relay://...` link, confirm the
   displayed SHA-256 fingerprint matches the relay's `check` output, then run
   **Test connection**. This performs the authenticated handshake and an
   encrypted probe echo; it does not route game traffic.

5. For a real measurement, use a target UDP echo endpoint you are authorized
   to probe and run **Measure** (minimum 100 alternating samples per path).
   Results are written only by that owner action to
   `%APPDATA%\RadialLauncher\lower_ping_results.json`; the UI labels them as
   UDP echo measurements, not a game-ping guarantee.

## 5. Run the relay

### systemd (recommended on a VPS)

```bash
sudo useradd --system --home /var/lib/radial-relay --shell /usr/sbin/nologin radial-relay
sudo install -d -o radial-relay -g radial-relay -m 0700 /var/lib/radial-relay
sudo install -m 0755 target/release/radial-relay /usr/local/bin/radial-relay
# Run section 3 keygen as radial-relay (or chown the files to that user).
sudo install -m 0644 crates/relay/deploy/radial-relay.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now radial-relay
sudo journalctl -u radial-relay -f
```

Open **UDP 41820** in the VPS firewall/security group. Do not expose any
other port for the relay; the relay is UDP-only.

### Docker

```bash
docker build -f crates/relay/Dockerfile -t radial-relay .
docker run -d --restart unless-stopped --name radial-relay \
  -p 41820:41820/udp \
  -v /srv/radial-relay:/data \
  radial-relay
```

Prepare `/srv/radial-relay` with section 3/4 files first and permissions
accessible only by the container user.

## 6. Key rotation

1. Generate a new key safely, copy it to `relay_key.txt`, and copy the old
   key to `relay_key.previous.txt`.
2. Keep the previous key configured while launchers import the new link and
   confirm the new fingerprint, then remove `relay_key.previous.txt` and
   restart the relay. The server refuses identical current/previous keys.

## 7. Verification and boundaries

Automated loopback tests cover handshake authentication, unknown-client
silence, stale/replayed handshake rejection, private-destination blocking,
allowed forwarding, rotation, configuration validation and CLI/file
lifecycle. Real VPS reachability, public firewall/NAT behavior, real game
traffic and steering verification require separate owner approval and are
not claimed here. The relay does not modify anti-cheat games automatically:
the launcher's anti-cheat registry blocks engagement unless the owner
explicitly opts in per game, and some anti-cheat policies may still prohibit
relay use.
