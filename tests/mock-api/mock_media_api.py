#!/usr/bin/env python3
"""Safe local mock for the Radial media-proxy contract (test-only).

Implements the exact request/response shape used by
crates/media/src/sources/proxy.rs:

    GET {base}/resolve?name=<raw>&candidates=<a|b|c>
    Header X-Radial-Token: <token>          (only when a token is configured)
    200 -> MediaResult JSON (PascalCase fields, see crates/media/src/models.rs)

No production API keys or real provider endpoints are involved. Start with:

    py -3.13 tests/mock-api/mock_media_api.py --port 8791

Then point the launcher's media proxy URL at http://127.0.0.1:8791
(Settings, or the disposable-profile settings file in E2E runs) and name a
game "mock:<scenario>" (or pass ?scenario=<name>) to select a failure mode.
See README.md in this directory for the full scenario matrix.
"""

import argparse
import json
import os
import struct
import sys
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

def make_png(width, height):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    raw = b"".join(b"\x00" + (b"\x38\xbd\xf8\xff" * width) for _ in range(height))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")

PNG_1X1 = make_png(1, 1)
PNG_WIDE = make_png(32, 16)


def media_result(**overrides):
    """Minimal valid MediaResult (PascalCase) with neutral fixture values."""
    body = {
        "Title": "Mock Game",
        "AppId": "mock-app-1",
        "IgdbGameId": "",
        "Source": "MockProxy",
        "Genre": "",
        "Description": "",
        "HeroUrl": "http://127.0.0.1:8791/img/ok.png",
        "PosterUrl": "",
        "LogoUrl": "",
        "CoverUrl": "",
        "VideoUrl": "",
        "VideoType": "",
        "VideoIds": [],
        "LocalHeroPath": "",
        "LocalLogoPath": "",
        "CachedAt": "",
        "LookupVersion": 6,
        "BackgroundCandidates": [],
        "AlternativeSteamMatches": [],
        "ImageSource": "MockProxy",
        "VideoSource": "",
        "SteamGridDbGameId": "",
        "DominantColor": "#191624",
        "IsPanoramicBackground": False,
        "SteamLookupResult": "",
        "IgdbLookupResult": "",
        "SteamGridDbLookupResult": "",
    }
    body.update(overrides)
    return body


class Handler(BaseHTTPRequestHandler):
    server_version = "RadialMockMedia/1.0"
    expected_token = os.environ.get("RADIAL_MOCK_TOKEN", "")

    def log_message(self, fmt, *args):  # concise stderr request log
        sys.stderr.write("%s - %s\n" % (self.address_string(), fmt % args))

    def _send(self, status, body, content_type="application/json", extra=None):
        data = body if isinstance(body, bytes) else body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def _scenario(self, query):
        name = (query.get("name", [""])[0] or "").strip()
        scenario = query.get("scenario", [""])[0].strip().lower()
        if not scenario and name.lower().startswith("mock:"):
            scenario = name.split(":", 1)[1].strip().lower()
        return scenario or "ok", name

    def do_GET(self):
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        path = parsed.path.rstrip("/") or "/"

        if path == "/health":
            return self._send(200, json.dumps({"status": "ok"}))

        if path == "/img/ok.png":
            return self._send(200, PNG_1X1, "image/png")
        if path == "/img/wide.png":
            return self._send(200, PNG_WIDE, "image/png")
        if path == "/img/corrupt":
            return self._send(200, b"this is not an image", "application/octet-stream")
        if path == "/video/broken.mp4":
            return self._send(404, b"not found", "text/plain")

        if path != "/resolve":
            return self._send(404, json.dumps({"error": "not found"}))

        scenario, _name = self._scenario(query)
        host, port = self.server.server_address
        base = f"http://{host}:{port}"

        # Token gate (mirrors the worker's shared-secret check).
        if self.expected_token and self.headers.get("X-Radial-Token", "") != self.expected_token:
            if scenario != "ok":
                pass  # explicit scenarios below still win for failure testing
            else:
                return self._send(401, json.dumps({"error": "unauthorized"}))

        if scenario == "unauthorized":
            return self._send(401, json.dumps({"error": "unauthorized"}))
        if scenario == "rate_limited":
            return self._send(429, json.dumps({"error": "rate limited"}),
                              extra={"Retry-After": "2"})
        if scenario == "server_error":
            return self._send(500, json.dumps({"error": "internal"}))
        if scenario == "not_found":
            return self._send(404, json.dumps({"error": "no match"}))
        if scenario == "timeout":
            time.sleep(float(os.environ.get("RADIAL_MOCK_TIMEOUT_SECS", "35")))
            return self._send(200, json.dumps(media_result(HeroUrl=f"{base}/img/ok.png")))
        if scenario == "delayed":
            time.sleep(float(os.environ.get("RADIAL_MOCK_DELAY_SECS", "3")))
            return self._send(200, json.dumps(media_result(HeroUrl=f"{base}/img/ok.png")))
        if scenario == "invalid_json":
            return self._send(200, "{not json", "application/json")
        if scenario == "missing_fields":
            return self._send(200, "{}")
        if scenario == "empty_media":
            return self._send(200, json.dumps(media_result(HeroUrl="", ImageSource="")))
        if scenario == "bad_image_url":
            return self._send(200, json.dumps(media_result(
                HeroUrl="http://127.0.0.1:9/unreachable.jpg")))
        if scenario == "corrupt_image":
            return self._send(200, json.dumps(media_result(
                HeroUrl=f"{base}/img/corrupt")))
        if scenario == "missing_video":
            return self._send(200, json.dumps(media_result(HeroUrl=f"{base}/img/ok.png", VideoIds=[], VideoUrl="")))
        if scenario == "video_ok":
            return self._send(200, json.dumps(media_result(
                HeroUrl=f"{base}/img/ok.png",
                VideoUrl=f"{base}/video/ok.mp4",
                VideoType="mp4",
                VideoSource="MockProxy",
            )))
        if scenario == "bad_video_url":
            return self._send(200, json.dumps(media_result(
                HeroUrl=f"{base}/img/ok.png",
                VideoUrl="file:///C:/invalid/video.mp4",
                VideoType="mp4",
                VideoSource="MockProxy",
            )))

        # default: ok
        return self._send(200, json.dumps(media_result(HeroUrl=f"{base}/img/ok.png")))


def main():
    ap = argparse.ArgumentParser(description="Radial mock media proxy (test-only)")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8791)
    args = ap.parse_args()
    server = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"mock media api listening on http://{args.host}:{args.port} (Ctrl+C to stop)",
          file=sys.stderr)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        server.shutdown()


if __name__ == "__main__":
    main()
