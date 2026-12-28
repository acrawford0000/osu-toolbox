# mapset-verifier working brief

## Slint migration

User approved the released Toolbox layout for Toolbox only and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The mapset-verifier workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse verifier-core, mapsets and the shared native controls.
- Verify a local set and inspect rule findings. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox only, WGPU and software. The callback checks passed with temporary data. Afterimage example is ready with six scopes and nonempty findings.
- Next release comparison against v0.10.1, a1b3b61. Select a timed finding in a fixture set. Follow it through Timeline and Matrix, then fail F5 and verify the previous report remains.
