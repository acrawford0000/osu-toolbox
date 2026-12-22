"""Validate repository Codex files offline. Pass --live to exercise both MCP servers."""

import argparse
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
EFFORT = {
    "project_reviewer": "high", "feature_completeness": "xhigh",
    "ui_workflow": "high", "component_reviewer": "medium",
    "ui_designer": "high", "visual_design_reviewer": "high",
    "backend_reviewer": "xhigh", "svelte-file-editor": "medium",
}
SKILLS = ("rust-skills", "svelte-development", "ui-ux-pro-max")
SERVERS = {
    "svelte": ("@sveltejs/mcp", []),
    "shadcn": ("@jpisnice/shadcn-ui-mcp-server", ["--framework", "svelte", "--mode", "stdio"]),
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_config():
    codex = ROOT / ".codex"
    config = tomllib.loads((codex / "config.toml").read_text("utf-8"))
    require(config["agents"]["max_depth"] == 1, "Subagents must not delegate")
    require("apply_theme" in config["mcp_servers"]["shadcn"]["disabled_tools"],
            "Keep direct theme writes disabled")
    for name, effort in EFFORT.items():
        agent = tomllib.loads((codex / "agents" / f"{name}.toml").read_text("utf-8"))
        for key, expected in (("name", name), ("model", "gpt-6.3-astra"),
                              ("model_reasoning_effort", effort)):
            require(agent.get(key) == expected, f"{name}: expected {key} = {expected}")
        for key in ("description", "developer_instructions"):
            value = agent.get(key)
            require(isinstance(value, str) and value.strip(), f"{name}: missing {key}")

    skills = ROOT / ".agents" / "skills"
    require([p.parent.name for p in skills.glob("svelte*/SKILL.md")] == ["svelte-development"],
            "Expected a single Svelte skill")
    for name in SKILLS:
        skill = ROOT / ".agents" / "skills" / name / "SKILL.md"
        header, end, body = skill.read_text("utf-8").partition("\n---\n")
        require(header.startswith("---\n") and f"name: {name}" in header.splitlines()
                and "\ndescription: " in header and end and body.strip(), f"Invalid {skill}")

    # Validate the complete command before passing repository-controlled arguments to npx.
    servers = config["mcp_servers"]
    for name, (package, flags) in SERVERS.items():
        server = servers[name]
        args = server["args"]
        require(server.get("enabled", True) is True and server["command"] == "npx"
                and isinstance(args, list) and len(args) >= 2 and args[0] == "-y"
                and re.fullmatch(re.escape(package) + r"@[0-9]+\.[0-9]+\.[0-9]+", args[1])
                and args[2:] == flags, f"{name}: expected enabled npx -y {package}@X.Y.Z {' '.join(flags)}")
    print(f"Validated {len(EFFORT)} agents, {len(SKILLS)} skills and {len(SERVERS)} MCP commands.")
    return servers


async def probe(process, name):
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


async def check_live(servers):
    npx = shutil.which("npx")
    require(npx, "Install Node.js with npx to run --live")
    # Only forward runtime paths. These probes need no credentials.
    keys = ("PATH", "PATHEXT", "SystemRoot", "ComSpec", "HOME", "USERPROFILE", "APPDATA",
            "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR", "XDG_CACHE_HOME", "NODE_EXTRA_CA_CERTS")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    for name in SERVERS:
        server = servers[name]
        process = await asyncio.create_subprocess_exec(
            npx, *server["args"], cwd=ROOT, env=env, start_new_session=os.name != "nt",
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
        try:
            async with asyncio.timeout(server.get("startup_timeout_sec", 60)):
                await probe(process, name)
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="run npx and fetch a public shadcn button")
    options = parser.parse_args()
    try:
        settings = check_config()
        if options.live:
            asyncio.run(check_live(settings))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Codex check failed: {error}") from None
