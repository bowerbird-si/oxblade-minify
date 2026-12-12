#!/usr/bin/env python3
"""Writes the seed inputs of fuzz/corpus from the conformance cases, plus a few written by hand.

Run from anywhere: `python3 fuzz/seeds.py`. The minifiers' seeds are the cases' inputs, by case id;
`document` gets each document case twice, with a first byte that picks the settings; the other two
targets get frames and paths written below.
"""

import base64
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "conformance" / "fixtures"
CORPUS = ROOT / "fuzz" / "corpus"


def cases(group: str) -> list[dict]:
    with (FIXTURES / f"{group}.json").open(encoding="utf-8") as handle:
        return json.load(handle)["cases"]


def raw(value) -> bytes:
    """A case's byte string: itself, or what its `base64` object holds."""
    if isinstance(value, dict):
        return base64.b64decode(value["base64"])

    return value.encode("utf-8") if isinstance(value, str) else b""


def seed(target: str, name: str, data: bytes) -> None:
    directory = CORPUS / target
    directory.mkdir(parents=True, exist_ok=True)
    (directory / name).write_bytes(data)


def minifiers(target: str, groups: list[str], field: str) -> None:
    for group in groups:
        for case in cases(group):
            seed(target, case["id"], raw(case.get(field, "")))


def documents() -> None:
    for case in cases("document"):
        for settings, name in ((0x07, "all-stages"), (0xFF, "php-policy"), (0x02, "css-only")):
            seed("document", f"{case['id']}-{name}", bytes([settings]) + raw(case.get("html", "")))


def frames() -> None:
    """Statuses and headers of `middleware_frame`: two bytes of status, then NUL-ended names and values."""
    ordinary = [(200, []), (201, []), (302, [("location", "https://example.com/next")]), (404, [])]
    bodyless = [(status, []) for status in (100, 101, 103, 204, 206, 304)]
    refused = [
        (200, [("content-disposition", 'attachment; filename="page.html"')]),
        (200, [("content-range", "bytes 0-50/100")]),
        (200, [("trailer", "X-Checksum")]),
        (200, [("transfer-encoding", "chunked")]),
        (200, [("etag", '"abc123"')]),
        (200, [("content-md5", "Q2hlY2sgSW50ZWdyaXR5IQ==")]),
        (200, [("content-digest", "sha-256=:AAAAAAAA:")]),
        (200, [("repr-digest", "sha-256=:AAAAAAAA:")]),
        (200, [("digest", "sha-256=:AAAAAAAA:")]),
        (200, [("content-encoding", "gzip")]),
        (200, [("content-security-policy", "script-src 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='")]),
        (200, [("content-type", "text/plain; charset=UTF-8")]),
        (200, [("content-type", "application/json")]),
    ]
    kept = [
        (200, [("content-encoding", "identity")]),
        (200, [("content-security-policy", "script-src 'self' 'nonce-abc'")]),
        (200, [("content-type", "text/html; charset=iso-8859-1")]),
        (200, [("cache-control", "no-cache, no-store"), ("content-type", "TEXT/HTML")]),
        (200, [("ETag", '"abc123"')]),
    ]

    for index, (status, headers) in enumerate(ordinary + bodyless + refused + kept):
        frame = status.to_bytes(2, "little") + b"".join(f"{name}\0{value}\0".encode() for name, value in headers)
        seed("middleware_frame", f"frame-{index:02}", frame)


def paths() -> None:
    """Request paths of `asset_path`, as the route decodes them."""
    for index, path in enumerate(
        [
            "css/app.css",
            "js/app.js",
            "/css/app.css",
            "//css/app.css",
            "./css/app.css",
            "css/../css/app.css",
            "css/nested/theme.css",
            "UPPER.CSS",
            "app.Js",
            ".css",
            "css/link.css",
            "link-dir/app.css",
            "css/%2e.css",
            "css/with space.css",
            "css/dir.css",
            "css/dir.css/inner.css",
            "css/escape.css",
            "css/loop.css",
            "css/dangling.css",
            "css/link.txt",
            "../secret/secret.css",
            "../../etc/passwd",
            "/etc/passwd",
            "..\\composer.json",
            "\\css\\app.css",
            "css/app.css\0",
            "css/app\0.css",
            "notes.txt",
            "views/page.blade.php",
            "css/no-extension",
            "css/trailing-dot.",
            "css/app.css.bak",
            "archive.css.zip",
            "css/missing.css",
            "",
            "/",
            "%2e%2e/secret/secret.css",
        ]
    ):
        seed("asset_path", f"path-{index:02}", path.encode())


def main() -> int:
    minifiers("css", ["css", "random-css"], "css")
    minifiers("javascript", ["javascript", "random-javascript"], "js")
    minifiers("html", ["html", "random-html"], "html")
    documents()
    frames()
    paths()
    for name, data in {
        "root": b"/\\0/",
        "encoded-slash": b"/a%2Fb\\0a/b\\0a%2Fb",
        "decoded-once": b"/a%252Fb\\0a%2Fb",
        "invalid-utf8": b"/%ff\\0*",
        "invalid-percent": b"/a%2%bb\\0a*",
        "unicode": "/%C3%BC/x\\0ü/*".encode(),
    }.items():
        seed("request_path", name, data)
    counts = {directory.name: len(list(directory.iterdir())) for directory in sorted(CORPUS.iterdir())}
    print(", ".join(f"{name}: {count}" for name, count in counts.items()))

    return 0


if __name__ == "__main__":
    sys.exit(main())
