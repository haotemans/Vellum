"""Exercise bundled MCP on the exact Windows artifact in an isolated profile."""
import json
import os
from pathlib import Path
import subprocess
import sys

exe, profile = map(Path, sys.argv[1:])
env = dict(os.environ, LOCALAPPDATA=str(profile))


def cli(*args):
    return subprocess.run([str(exe), "--cli", *args], env=env,
                          encoding="utf-8", capture_output=True, timeout=12, check=True).stdout.strip()


def rpc(flags, operations):
    payload = [{"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-11-25"}},
               {"jsonrpc": "2.0", "method": "notifications/initialized"}]
    for i, (method, params) in enumerate(operations, 2):
        payload.append({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
    p = subprocess.run([str(exe), "--cli", "mcp", *flags], env=env,
                       input="\n".join(map(json.dumps, payload)) + "\n",
                       encoding="utf-8", capture_output=True, timeout=18, check=True)
    rows = list(map(json.loads, p.stdout.splitlines()))
    assert [row["id"] for row in rows] == list(range(1, len(operations) + 2)), rows
    return [row["result"] for row in rows[1:]]


def call(name, **args):
    return "tools/call", {"name": name, "arguments": args}


def data(result):
    assert not result["isError"], result
    return json.loads(result["content"][0]["text"])


assert Path(cli("--data-dir")).resolve() == (profile / "Huige").resolve()
snap = json.loads(cli("agent", "snapshot"))
v = snap["version"]
assert v == 0, "Expected a fresh profile"
v = json.loads(cli("agent", "apply", str(v), json.dumps({"op": "add_scene"}), "--approve"))["version"]
v = json.loads(cli("agent", "apply", str(v), json.dumps(
    {"op": "select", "selected": {"scene": 1, "panel": 1}}), "--approve"))["version"]
v = json.loads(cli("agent", "apply", str(v), json.dumps(
    {"op": "prompt", "positive": "isolated image fixture", "negative": ""}), "--approve"))["version"]

public, blocked = rpc([], [("tools/list", {}), call("huige_read_selected_comic_panel")])
assert len(public["tools"]) == 2 and blocked["isError"]
generate = call("huige_generate_image", expectedVersion=str(v))
read = call("huige_saved_prompt")
basic = ["--allow-prompt-read", "--allow-studio-read"]
assert rpc(basic, [read, generate])[1]["isError"]
direct = basic + ["--allow-image-once=novelai:1:isolated-smoke"]
listed, unseen, _, stale, override = rpc(direct, [
    ("tools/list", {}), generate, read,
    call("huige_generate_image", expectedVersion="0"),
    call("huige_generate_image", expectedVersion=str(v), provider="gemini")])
assert any(t["name"] == "huige_generate_image" for t in listed["tools"])
assert all(r["isError"] for r in (unseen, stale, override))
read_only, blocked_review, blocked_write = rpc(
    ["--allow-prompt-read", "--allow-studio-read"],
    [("tools/list", {}), call("huige_request_image_review"), call("huige_set_asset_mark")])
assert blocked_review["isError"] and blocked_write["isError"]
panel = data(rpc(["--allow-studio-read"], [call("huige_read_selected_comic_panel")])[0])
id_ = panel["panel"]["id"]
assert panel["version"] == str(v) and id_
flags = ["--allow-prompt-read", "--allow-studio-read", "--allow-comic-write",
         "--allow-asset-mark", "--allow-image-review"]
review = call("huige_request_image_review", expectedVersion=str(v + 1), requestId="exe-smoke")
edit = call("huige_save_selected_comic_note", expectedVersion=str(v), panelId=id_, note="MCP note")
denied, _, saved, stale, assets, _, queued, retry = rpc(flags, [
    edit, call("huige_read_selected_comic_panel"), edit, edit,
    call("huige_list_assets", kind="output"), call("huige_saved_prompt"), review, review])
assert denied["isError"] and stale["isError"]
assert data(saved)["panel"]["note"] == "MCP note" and data(saved)["version"] == str(v + 1)
assert data(assets)["items"] == []
assert data(queued) == data(retry) and data(queued)["status"] == "pending" and not data(queued)["dispatched"]
status = subprocess.run([str(exe), "--cli", "agent", "generation-status", "mcp-review-exe-smoke"],
                        env=env, capture_output=True, timeout=12)
assert status.returncode != 0, "Review must not queue a generation or incur a charge"
events = [json.loads(line) for line in cli("agent", "events", str(v)).splitlines()]
assert len(events) == 1 and events[0]["origin"] == "mcp"
print("PASS: bundled MCP permissions, shared comic revision, asset query and non-billing review replay")

# Local layers share a ledger across independent processes. No network grant.
import struct
import zlib

def chunk(kind, content):
    return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))

def fixture(name, pixel):
    path = profile / name
    raw = (b"\0" + bytes(pixel) * 160) * 90
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B",160,90,8,6,0,0,0))
                     + chunk(b"IDAT",zlib.compress(raw)) + chunk(b"IEND",b""))
    item = Path(json.loads(cli("gallery","import",str(path)))["original"])
    return f"materials-{item.parent.name}-png"

def apply(version, index, op, **kw):
    return json.loads(cli("layers","apply",str(version),str(index),json.dumps(dict(op=op,**kw))))

assert json.loads(cli("layers"))["version"] == 0
bg = fixture("ground.png",[20,80,150,255])
fg = fixture("overlay.png",[240,180,100,120])
apply(0,0,"start",id=bg)
apply(1,0,"add",id=fg)
apply(2,1,"transform",x=8,y=12,scale=70,opacity=80)
assert apply(3,1,"undo")["layers"][1]["scale"] == 100
assert apply(4,1,"redo")["layers"][1]["scale"] == 70
assert json.loads(cli("layers","export","5"))["assetId"].startswith("materials-")
assert len(json.loads(cli("layers","events","0"))) == 5
assert subprocess.run([str(exe),"--cli","layers-generate"],env=env,capture_output=True,timeout=10).returncode != 0
print("PASS: offline layer history, transform, undo, redo, export and missing approval")
