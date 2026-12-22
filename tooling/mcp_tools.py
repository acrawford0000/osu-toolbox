"""Pinned, credential-free MCP transport shared by validation and live probes."""

import asyncio
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
SERVERS = {
    "svelte": ("@sveltejs/mcp", []),
    "shadcn": ("@jpisnice/shadcn-ui-mcp-server", ["--framework", "svelte", "--mode", "stdio"]),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def server_settings(config):
    # Validate the complete command before passing repository-controlled arguments to npx.
    servers = config["mcp_servers"]
    for name, (package, flags) in SERVERS.items():
        server = servers[name]
        args = server["args"]
        require(server.get("enabled", True) is True and server["command"] == "npx"
                and isinstance(args, list) and len(args) >= 2 and args[0] == "-y"
                and re.fullmatch(re.escape(package) + r"@[0-9]+\.[0-9]+\.[0-9]+", args[1])
                and args[2:] == flags, f"{name}: expected enabled npx -y {package}@X.Y.Z {' '.join(flags)}")
    return servers


async def probe(process, name, paths=None):
    async def request(number, method, **params):
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if number is not None:
            message["id"] = number
        process.stdin.write((json.dumps(message) + "\n").encode())
        await process.stdin.drain()
        while number is not None:
            line = await process.stdout.readline()
            require(line, f"{name}: server closed during {method}. Check npx and network access.")
            reply = json.loads(line)
            if reply.get("id") == number:
                require("result" in reply and not reply["result"].get("isError"),
                        f"{name}: {method} failed. Check server availability and rate limits.")
                return reply["result"]

    handshake = await request(1, "initialize", protocolVersion="2025-06-18", capabilities={},
                              clientInfo={"name": "osu-toolbox-check", "version": "1"})
    require("tools" in handshake["capabilities"], f"{name}: missing tools capability")
    await request(None, "notifications/initialized")
    tools = {item["name"] for item in (await request(2, "tools/list"))["tools"]}
    if name == "svelte":
        require({"svelte-autofixer", "list-sections", "get-documentation"} <= tools,
                "Svelte documentation or autofixer tools missing")
        manifest = ROOT / "node_modules" / "svelte" / "package.json"
        version = json.loads(manifest.read_text("utf-8"))["version"] if manifest.exists() else 5
        if paths is not None:
            failed = 0
            for index, path in enumerate(paths, 3):
                result = await request(index, "tools/call", name="svelte-autofixer", arguments={
                    "code": (ROOT / path).read_text("utf-8"), "filename": Path(path).name,
                    "desired_svelte_version": version,
                })
                data = result["structuredContent"]
                issues = data["issues"]
                suggestions = data.get("suggestions", [])
                if issues or suggestions:
                    print(f"{path}: {len(issues)} issues, {len(suggestions)} suggestions")
                    for message in dict.fromkeys(issues):
                        print(f"  {message}")
                    if os.environ.get("TOOLBOX_SVELTE_DETAILS") == "1":
                        for message in dict.fromkeys(suggestions):
                            print(f"  {message}")
                failed += bool(issues)
            print(f"Checked {len(paths)} Svelte files in one MCP session.")
            require(not failed, f"Correct issues in {failed} files and rerun")
            return
        result = await request(3, "tools/call", name="svelte-autofixer", arguments={
            "code": "<p>Ready</p>", "filename": "Smoke.svelte", "desired_svelte_version": version,
        })
        require(result["structuredContent"]["issues"] == [], "Svelte autofixer rejected Smoke.svelte")
        print(f"Svelte MCP listed {len(tools)} tools and checked Smoke.svelte.")
    else:
        require("get_component" in tools, "Missing shadcn get_component tool")
        result = await request(3, "tools/call", name="get_component", arguments={"componentName": "button"})
        source = "\n".join(item.get("text", "") for item in result["content"])
        require(all(marker in source for marker in ("<script", "$props()", "<button")),
                "shadcn did not return a Svelte 5 button")
        print(f"shadcn MCP listed {len(tools)} tools and returned a Svelte 5 button.")


async def check_live(servers, paths=None):
    npx = shutil.which("npx")
    require(npx, "Install Node.js with npx to run --live")
    # Only forward runtime paths. These probes need no credentials.
    keys = ("PATH", "PATHEXT", "SystemRoot", "ComSpec", "HOME", "USERPROFILE", "APPDATA",
            "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR", "XDG_CACHE_HOME", "NODE_EXTRA_CA_CERTS")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    for name in servers:
        server = servers[name]
        process = await asyncio.create_subprocess_exec(
            npx, *server["args"], cwd=ROOT, env=env, limit=8 << 20, start_new_session=os.name != "nt",
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
        try:
            async with asyncio.timeout(server.get("startup_timeout_sec", 60) + 10 * len(paths or [])):
                await probe(process, name, paths)
        except TimeoutError:
            raise ValueError(f"{name}: MCP probe timed out") from None
        finally:
            process.stdin.close()
            try:
                await asyncio.wait_for(process.wait(), 3)
            except TimeoutError:
                # npx may leave a child holding stdout open if startup stalls.
                if os.name == "nt":
                    subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)],
                                   stdout=subprocess.DEVNULL, timeout=5)
                else:
                    os.killpg(process.pid, signal.SIGKILL)
                await asyncio.wait_for(process.wait(), 5)

if __name__ == "__main__":
    import sys

    config = tomllib.loads((ROOT / ".codex/config.toml").read_text("utf-8"))
    server = server_settings(config)["svelte"]
    paths = json.load(sys.stdin.buffer)
    for path in paths:
        source = (ROOT / path).resolve(strict=True)
        require(source.is_relative_to(ROOT) and source.is_file() and
                source.name.endswith((".svelte", ".svelte.js", ".svelte.ts")), "Invalid Svelte path")
    try:
        asyncio.run(check_live({"svelte": server}, paths))
    except (ValueError, OSError, KeyError) as error:
        raise SystemExit(f"Svelte validation failed: {error}") from None
