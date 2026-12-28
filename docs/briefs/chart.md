# chart working brief

## Slint migration

User approved the released Toolbox layout for Toolbox and standalone and waived the A/B/C pause. Preserve newer behavior, accessibility and offline use. The chart workstream owns the module. Parent owns the host, verification and sign-off.

- Reuse chart-data, chart-engine and the shared native controls.
- Try sample, edit roster and compare metrics. Check cancellation, restart and failure recovery.
- [Workflow evidence](../slint-workflows.md) and [integration status, revisions and reviews](../slint-port.md). Native parity is pending.

### Compiled evidence

- Run hosts15, ff44def, Toolbox and standalone, WGPU and software. The callback checks passed with temporary data. Three sample lines include Kiri. Hiding Kiri leaves indices 0 and 2.
- Next release comparison against v0.10.1, a1b3b61. Switch to rank and inspect two equidistant observations. Verify inverted rank and the earlier UTC sample.
- Username lookup and opt-in public updates landed in 867160b. Live account behavior remains open.

### Global rank hover comparison with a1b3b61

- The release uses an inverted Global rank axis and selects each player's nearest observation independently. Equal distances favor the earlier UTC time. Native already does both. The cursor header and accessible description now show minutes while saved observations retain seconds and milliseconds.
- With Try sample and Global rank, inspect Nov 25, 2024 at 12:00 UTC (85.5 / 122). Kiri shows 28,378 from Nov 23 at noon. Just to the right, Kiri shows 28,027 from Nov 27 at noon and the marker moves up. Use the exact fraction for the tie because a pixel can land on either side.
- Slint 1.19.1 diagnostics and Rust formatting passed. Parent to run the chart tests and verify hover in both hosts.
