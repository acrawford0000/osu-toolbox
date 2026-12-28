# Technical references

Prefer the source version in Cargo.lock and the corresponding Cargo registry files over examples for other wgpu versions.

- [wgpu source](https://github.com/gfx-rs/wgpu) for queue writes, validation, feature negotiation, command recording and native backend behavior.
- [WGSL specification](https://www.w3.org/TR/WGSL/) for address spaces, memory layout and shader semantics.
- [Khronos Vulkan Samples](https://github.com/KhronosGroup/Vulkan-Samples) for synchronization, rendering and resource lifetime examples.
- [NVIDIA Vulkan guidance](https://developer.nvidia.com/blog/vulkan-dos-donts/) and [AMD RDNA performance guide](https://gpuopen.com/learn/rdna-performance-guide/) for hardware-specific hypotheses. Verify each on the target device.
- [RenderDoc](https://renderdoc.org/docs/) for frame capture and pixel history.
- [WebGPU skill](https://github.com/cazala/webgpu-skill/tree/e4398058672173cf596379a816bb99fdb67c71b8) for portable validation and resource ownership. Adapt browser-specific steps to the host.

## Specialist inputs

The workflow is an original synthesis. These sources are optional background reading. No third-party command runners, hooks or subagents are required.

- [Rust rendering, profiling and WGSL](https://github.com/sunsided/gamedev-skills/tree/83dd8ec31d8d2d1e911dba27bfa8687e1b49d880/gamedev)
- [Shader specialist archive](https://github.com/majiayu000/claude-skill-registry-data/blob/a21980a5b576646393ed574f158d7dd92fae4c3f/devops/wgpu-shader-specialist/SKILL.md)
- [Vulkan engineering](https://github.com/j4flmao/agent-skills/blob/bee4cfce58544ee4cb602cd12a4be61ee8956886/skills/game/game-development/vulkan/SKILL.md)
- [GPU frame inspection](https://github.com/rudybear/renderdoc-skill/tree/de33576fa0a4ee739b4b0434d10d710880d604c6/.claude/skills/renderdoc-gpu-debug)
- [Render specialist](https://github.com/kessriga/game-studio/blob/55b25ce8fd4c69259906b1126d5e5efdf2a170b7/agents/bevy-render-specialist.md) for review questions only. This renderer uses direct wgpu.
- [WebGPU skill source](https://github.com/cazala/webgpu-skill/tree/e4398058672173cf596379a816bb99fdb67c71b8)
