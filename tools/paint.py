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
key is gone. A request that fails leaves NAME-<run>-failed.json instead
(status, error, request id, seconds), since a failed call may still have
been billed. Nothing else is sent: only the prompt and the given images.

Two routes. The default, --route responses, starts the painting in the
background through the Responses API (a small mainline model calls the
image tool) and then asks after it every few seconds, so no single request
lasts long: some networks cut any request at about 30 s, which a
high-quality painting outlasts. The mainline model writes the image tool's
prompt itself, so it is told to pass the given prompt on as written, adding
no labels of genre, game, studio or artist; the prompt it actually sent is
kept as each output's revised_prompt. --route images calls the Images API
directly, streaming the answer (one partial image) unless --no-stream;
it is fine wherever long requests survive.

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
RESPONSES = "https://api.openai.com/v1/responses"
# The small model that calls the image tool on the responses route.
MAINLINE = "gpt-5.4-mini-2026-03-17"
# What it is told. Left to itself it rewrites the prompt and may add
# generic labels ("classic RPG ..."); prompts here describe the look in
# craft terms only.
MAINLINE_INSTRUCTIONS = (
    "Call the image tool once. Its prompt is the user's text, passed on as written: "
    "do not summarise, reorder or reword it, and add nothing to it, above all no "
    "genre, game, studio, artist or franchise names or labels."
)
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


class Failure(Exception):
    def __init__(self, status: int | None, error: str, request_id: str = ""):
        super().__init__(error)
        self.status, self.error, self.request_id = status, error, request_id


def read_stream(resp) -> dict:
    """Collect a streamed answer (server-sent events) into the shape of a
    whole one: the finished images, their usage, how many partials came."""
    images, usage, partials, data = [], {}, 0, []
    for raw in resp:
        line = raw.decode().rstrip("\r\n")
        if line.startswith("data:"):
            data.append(line[5:].strip())
            continue
        if line or not data:
            continue
        event = json.loads("\n".join(data))
        data = []
        kind = event.get("type", "")
        if kind.endswith(".partial_image"):
            partials += 1
        elif kind.endswith(".completed"):
            images.append({"b64_json": event["b64_json"]})
            usage = event.get("usage") or usage
        elif kind == "error" or "error" in event:
            raise Failure(None, json.dumps(event.get("error", event)))
    return {"created": None, "data": images, "usage": usage, "partials": partials}


def request(url: str, key: str, body: dict | None = None) -> tuple[dict, str]:
    """One short JSON request (POST with a body, else GET)."""
    data = None if body is None else json.dumps(body).encode()
    headers = {"Authorization": f"Bearer {key}"}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method="GET" if data is None else "POST")
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            return json.loads(resp.read()), resp.headers.get("x-request-id", "")
    except urllib.error.HTTPError as e:
        raise Failure(e.code, e.read().decode(errors="replace"), e.headers.get("x-request-id", "")) from e
    except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
        raise Failure(None, str(e)) from e


def via_responses(prompt: str, params: dict, refs: list[Path], key: str, mainline: str) -> tuple[dict, str]:
    """Paint in the background through the Responses API's image tool,
    asking after it every few seconds. Answers in the Images API's shape."""
    tool = {
        "type": "image_generation",
        "model": params["model"],
        "size": params["size"],
        "quality": params["quality"],
        "background": params["background"],
        "output_format": "png",
        "action": "edit" if refs else "generate",
    }
    content = [{"type": "input_text", "text": prompt}]
    for r in refs:
        kind = "image/webp" if r.suffix.lower() == ".webp" else "image/png"
        data = base64.b64encode(r.read_bytes()).decode()
        content.append({"type": "input_image", "image_url": f"data:{kind};base64,{data}"})
    body = {
        "model": mainline,
        "background": True,
        "instructions": MAINLINE_INSTRUCTIONS,
        "input": [{"role": "user", "content": content}],
        "tools": [tool],
        "tool_choice": {"type": "image_generation"},
    }
    resp, request_id = request(RESPONSES, key, body)
    rid = resp["id"]
    deadline = time.time() + 900
    while resp.get("status") in ("queued", "in_progress"):
        if time.time() > deadline:
            # Cancel it, so a painting nobody will collect cannot start (and
            # be billed) later.
            try:
                cancelled = request(f"{RESPONSES}/{rid}/cancel", key, {})[0].get("status")
            except Failure as f:
                cancelled = f"not cancelled: {f.error[:200]}"
            raise Failure(None, f"still {resp.get('status')} after 900 s (response {rid}; {cancelled})", request_id)
        time.sleep(3)
        resp, _ = request(f"{RESPONSES}/{rid}", key)
    calls = [o for o in resp.get("output", []) if o.get("type") == "image_generation_call"]
    images = [{"b64_json": c["result"], "revised_prompt": c.get("revised_prompt")} for c in calls if c.get("result")]
    if resp.get("status") != "completed" or not images:
        detail = {k: resp.get(k) for k in ("status", "error", "incomplete_details")}
        raise Failure(None, json.dumps(detail), request_id)
    tool_usage = [c["usage"] for c in calls if c.get("usage")]
    return {
        "created": resp.get("created_at"),
        "data": images,
        # The image tool's own tokens where reported; the mainline model's
        # are kept apart.
        "usage": tool_usage[0] if len(tool_usage) == 1 else {},
        "mainline_usage": resp.get("usage", {}),
        "response_id": rid,
    }, request_id


def call(endpoint: str, body: bytes, content_type: str, key: str, stream: bool) -> tuple[dict, str]:
    req = urllib.request.Request(
        f"{API}/{endpoint}",
        data=body,
        headers={"Authorization": f"Bearer {key}", "Content-Type": content_type},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=900) as resp:
            request_id = resp.headers.get("x-request-id", "")
            answer = read_stream(resp) if stream else json.loads(resp.read())
            return answer, request_id
    except urllib.error.HTTPError as e:
        raise Failure(e.code, e.read().decode(errors="replace"), e.headers.get("x-request-id", "")) from e
    except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
        raise Failure(None, str(e)) from e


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
    p.add_argument("--route", choices=["responses", "images"], default="responses")
    p.add_argument("--mainline", default=MAINLINE, help="the model that calls the image tool (responses route)")
    p.add_argument("--no-stream", action="store_true", help="images route: ask for the whole answer at once")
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
    stream = a.route == "images" and not a.no_stream
    if stream:
        params |= {"stream": True, "partial_images": 1}
    if a.route == "responses" and a.n != 1:
        p.error("the responses route paints one image per run")
    refs = [{"path": rel(r), "sha256": sha256(r.read_bytes()), "size": png_size(r.read_bytes())} for r in a.ref]
    endpoint = "generations" if a.mode == "gen" else "edits"
    route = {"route": a.route} | (
        {"mainline": a.mainline, "mainline_instructions": MAINLINE_INSTRUCTIONS} if a.route == "responses" else {}
    )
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
        fields = [(k, str(v).lower() if isinstance(v, bool) else str(v)) for k, v in params.items()]
        fields.append(("prompt", prompt))
        body, content_type = multipart(fields, [("image[]", r) for r in a.ref])

    started = time.time()
    run = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
    try:
        if a.route == "responses":
            resp, request_id = via_responses(prompt, params, a.ref, key, a.mainline)
        else:
            resp, request_id = call(endpoint, body, content_type, key, stream)
    except Failure as f:
        seconds = round(time.time() - started, 1)
        out.mkdir(parents=True, exist_ok=True)
        failed = {
            "tool": "tools/paint.py",
            "made_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
            "endpoint": f"/v1/images/{endpoint}",
            **route,
            **params,
            "prompt": prompt,
            "references": refs,
            "failed": {"status": f.status, "error": f.error[:2000], "request_id": f.request_id},
            "seconds": seconds,
        }
        (out / f"{a.name}-{run}-failed.json").write_text(json.dumps(failed, indent=1) + "\n")
        sys.exit(f"paint: {endpoint} failed after {seconds} s: HTTP {f.status}: {f.error[:500]}")
    seconds = round(time.time() - started, 1)
    if not resp.get("data"):
        sys.exit(f"paint: {endpoint} answered without an image after {seconds} s")

    out.mkdir(parents=True, exist_ok=True)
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
        **route,
        **({"response_id": resp["response_id"]} if "response_id" in resp else {}),
        **params,
        "prompt": prompt,
        "references": refs,
        "outputs": outputs,
        "usage": usage,
        **({"mainline_usage": resp["mainline_usage"]} if "mainline_usage" in resp else {}),
        "partial_images_received": resp.get("partials", 0),
        # The responses route may not report the image tool's tokens; then
        # the cost is unknown here (see the account's usage page).
        "cost_usd": round(cost(usage), 4) if usage else None,
        "rates_usd_per_million": RATES,
        "seconds": seconds,
    }
    (out / f"{a.name}-{run}.json").write_text(json.dumps(record, indent=1) + "\n")
    for o in outputs:
        print(o["file"], o["size"])
    price = "cost not reported" if record["cost_usd"] is None else f"about ${record['cost_usd']:.3f}"
    print(f"{len(outputs)} image(s), {seconds} s, {price}")


if __name__ == "__main__":
    main()
