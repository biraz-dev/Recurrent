#!/usr/bin/env python3
"""Paint game art with OpenAI's image models, and record how each image was made.

    python3 tools/paint.py gen NAME --prompt-file PROMPT.txt [options]
    python3 tools/paint.py edit NAME --prompt-file PROMPT.txt --ref IMG [--ref IMG ...] [options]

`gen` paints from the prompt alone; `edit` also sends up to 16 reference
images (the first is the one a mask would apply to). Each run writes, under
art/generated/NAME/ (or --out):

    NAME-<run>-<i>.png    the images, exactly as the API returned them
    NAME-<run>.json       how they were made: model, endpoint, prompt,
                          parameters, every reference's path and SHA-256,
                          each output's SHA-256 and size, the response's
                          token usage and its cost at the rates below

so the art stays reproducible and its provenance stays with it after the
key is gone. Nothing else is sent: only the prompt and the given images.

The key is read from OPENAI_API_KEY. Where a network proxy adds the key
itself (as in a Claude Code cloud session with a saved credential), set the
variable to any placeholder, e.g. OPENAI_API_KEY=proxy-injected.

Standard library only. Prompts describe the look in craft terms; never name
other games or send their screenshots.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import struct
import sys
import time
import urllib.error
import urllib.request
import uuid
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
API = "https://api.openai.com/v1/images"
# The dated snapshot keeps the look stable across a whole art pass.
DEFAULT_MODEL = "gpt-image-2.5-sunburst-2026-09-08"
# US dollars per million tokens for the GPT Image 2.x models: text input,
# image input, image output. Check them against OpenAI's pricing page; the
# recorded token counts are exact either way.
RATES = {"text_in": 5.0, "image_in": 8.0, "image_out": 30.0}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def png_size(data: bytes) -> tuple[int, int] | None:
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return struct.unpack(">II", data[16:24])


def rel(path: Path) -> str:
    try:
        return str(path.resolve().relative_to(ROOT))
    except ValueError:
        return str(path)


def multipart(fields: list[tuple[str, str]], files: list[tuple[str, Path]]) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    out = bytearray()
    for name, value in fields:
        out += f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n'.encode()
        out += value.encode() + b"\r\n"
    for name, path in files:
        kind = "image/webp" if path.suffix.lower() == ".webp" else "image/png"
        out += (
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"; '
            f'filename="{path.name}"\r\nContent-Type: {kind}\r\n\r\n'
        ).encode()
        out += path.read_bytes() + b"\r\n"
    out += f"--{boundary}--\r\n".encode()
    return bytes(out), f"multipart/form-data; boundary={boundary}"


def call(endpoint: str, body: bytes, content_type: str, key: str) -> tuple[dict, str]:
    req = urllib.request.Request(
        f"{API}/{endpoint}",
        data=body,
        headers={"Authorization": f"Bearer {key}", "Content-Type": content_type},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=900) as resp:
            return json.loads(resp.read()), resp.headers.get("x-request-id", "")
    except urllib.error.HTTPError as e:
        detail = e.read().decode(errors="replace")
        sys.exit(f"paint: HTTP {e.code} from {endpoint}: {detail}")


def cost(usage: dict) -> float:
    details = usage.get("input_tokens_details") or {}
    text_in = details.get("text_tokens", 0)
    image_in = details.get("image_tokens", 0)
    out = usage.get("output_tokens", 0)
    return (text_in * RATES["text_in"] + image_in * RATES["image_in"] + out * RATES["image_out"]) / 1e6


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("mode", choices=["gen", "edit"])
    p.add_argument("name", help="a short name for this piece of art; also its folder")
    p.add_argument("--prompt-file", type=Path, required=True)
    p.add_argument("--ref", type=Path, action="append", default=[], help="reference image (edit only)")
    p.add_argument("--model", default=DEFAULT_MODEL)
    p.add_argument("--size", default="1024x1024", help="WIDTHxHEIGHT, multiples of 16, or auto")
    p.add_argument("--quality", default="high", help="low, medium, high, xhigh or max")
    p.add_argument("--background", default="transparent", choices=["transparent", "opaque", "auto"])
    p.add_argument("--n", type=int, default=1)
    p.add_argument("--out", type=Path, help="folder (default art/generated/NAME)")
    p.add_argument("--dry-run", action="store_true", help="print the request and stop")
    a = p.parse_args()

    if a.mode == "edit" and not a.ref:
        p.error("edit needs at least one --ref")
    if a.mode == "gen" and a.ref:
        p.error("gen takes no --ref; use edit")
    if len(a.ref) > 16:
        p.error("at most 16 reference images")
    prompt = a.prompt_file.read_text().strip()
    out = a.out or ROOT / "art/generated" / a.name
    params = {
        "model": a.model,
        "size": a.size,
        "quality": a.quality,
        "background": a.background,
        "output_format": "png",
        "n": a.n,
    }
    refs = [{"path": rel(r), "sha256": sha256(r.read_bytes()), "size": png_size(r.read_bytes())} for r in a.ref]
    endpoint = "generations" if a.mode == "gen" else "edits"
    if a.dry_run:
        print(json.dumps({"endpoint": endpoint, "params": params, "refs": refs, "prompt": prompt}, indent=1))
        return
    key = os.environ.get("OPENAI_API_KEY")
    if not key:
        sys.exit("paint: set OPENAI_API_KEY (any placeholder where a proxy adds the key)")

    if a.mode == "gen":
        body = json.dumps({**params, "prompt": prompt}).encode()
        content_type = "application/json"
    else:
        fields = [(k, str(v)) for k, v in params.items()] + [("prompt", prompt)]
        body, content_type = multipart(fields, [("image[]", r) for r in a.ref])

    started = time.time()
    resp, request_id = call(endpoint, body, content_type, key)
    seconds = round(time.time() - started, 1)

    out.mkdir(parents=True, exist_ok=True)
    run = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
    outputs = []
    for i, item in enumerate(resp.get("data", []), 1):
        data = base64.b64decode(item["b64_json"])
        path = out / f"{a.name}-{run}-{i}.png"
        path.write_bytes(data)
        outputs.append({"file": rel(path), "sha256": sha256(data), "size": png_size(data)})
        if item.get("revised_prompt"):
            outputs[-1]["revised_prompt"] = item["revised_prompt"]
    usage = resp.get("usage", {})
    record = {
        "tool": "tools/paint.py",
        "made_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "api_created": resp.get("created"),
        "request_id": request_id,
        "endpoint": f"/v1/images/{endpoint}",
        **params,
        "prompt": prompt,
        "references": refs,
        "outputs": outputs,
        "usage": usage,
        "cost_usd": round(cost(usage), 4),
        "rates_usd_per_million": RATES,
        "seconds": seconds,
    }
    (out / f"{a.name}-{run}.json").write_text(json.dumps(record, indent=1) + "\n")
    for o in outputs:
        print(o["file"], o["size"])
    print(f"{len(outputs)} image(s), {seconds} s, about ${record['cost_usd']:.3f}")


if __name__ == "__main__":
    main()
