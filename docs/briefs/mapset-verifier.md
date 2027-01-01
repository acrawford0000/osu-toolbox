# mapset-verifier working brief

## Toolbox resources

The existing Overview reads media summaries from the immutable report. Search and filters now precede pagination. The saved-set fixture in [the route spec](../../tests/mapset-verifier.spec.ts) covers 205 files, matching basenames, metadata only, dimensions, audio tracks, codec fields, Home, hidden findings and jumps without rechecking. The same fixture passed with the [reference filter and opening spectrum](../mapset-verifier.md#file-references-and-spectrum). Verifier-core's general tests passed on synthetic shared storyboard, animation, sample, duplicate-name, opposite-phase stereo, silence, frame limit and omission cases. The Slint host omits optional inspection fields. Additional MP4 checks cover mixed orientations, both media header versions, omitted fields, unreadable sample entries and audio beyond the display cap. The saved-set browser fixture finds tracks by sample-entry code. Desktop WebView checks, broader video fixtures and cold and warm measurements remain open.

## Slint migration

User approved the released Toolbox layout for Toolbox only and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The mapset-verifier workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse verifier-core, mapsets and the shared native controls.
- Verify a local set and inspect rule findings. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox only, WGPU and software. The callback checks passed with temporary data. Afterimage example is ready with six scopes and nonempty findings.
- Next release comparison against v0.10.1, a1b3b61. Select a timed finding in a fixture set. Follow it through Timeline and Matrix, then fail F5 and verify the previous report remains.
