"""Validate repository Codex files offline. Pass --live to exercise both MCP servers."""

import argparse
import asyncio
import subprocess
import tomllib

from mcp_tools import ROOT, SERVERS, check_live, require, server_settings

EFFORT = {
    "project_reviewer": "high", "feature_completeness": "xhigh",
    "ui_workflow": "high", "component_reviewer": "medium",
    "ui_designer": "high", "visual_design_reviewer": "high",
    "backend_reviewer": "xhigh", "svelte-file-editor": "medium",
}
SKILLS = ("rust-skills", "svelte-development", "ui-ux-pro-max")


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

    servers = server_settings(config)
    print(f"Validated {len(EFFORT)} agents, {len(SKILLS)} skills and {len(SERVERS)} MCP commands.")
    return servers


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
