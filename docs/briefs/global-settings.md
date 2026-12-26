# Global Settings working brief

**Stage** Integration handoff · **Owner** Shared settings

## Goal and scope

Show Performance and its checkbox on entry at 1280×720, 1200×860 and larger sizes. Keep the Home selector, standalone navigation, username shortcut, scan results and API drafts. Stable and lazer share the same offline overlay. No host, storage or game changes.

## Design decision

Dalton delegated selection of two finalists and implementation of the best fit. The private 1280×720 Toolbox mockups A.png, B.png and C.png use the same synthetic desktop state. The independent visual review ranked them as follows.

1. **A, selected**. Full-width compact Performance with the checkbox before Customize overlay and the profiler below. Pair installations with updates, then player with API. This keeps the recording report readable and installation actions visible. Score Explorer retains its library controls beside installations.
2. **C, alternate**. Pair Performance with Default player, then show a separate profiler. Earlier player access costs space and separates related controls. No extra layout preference.

B used asymmetric columns that cramped updates and made Tab travel less predictable. Workflow and component reviews favored one mounted form per task, shared compact Panel and responsive Layout, and no extra navigation. Product review supported direct activation beside customization.

## Integration checks

All 26 targeted Chromium tests passed with synthetic desktop commands. The [settings tests](../../tests/global-settings.spec.ts) cover full visibility before interaction with populated folders at 1280×720, 1200×860 and 1920×1080, Space and Tab. API recovery, Medal Browser username focus, history and recording across navigation also passed. The 1280×720 overlay label moved from 1110 to 230 px in Toolbox, 1008 to 150 in Chart and 1266 to 121 in Score Explorer. Responsive checks reached 320 px. Independent visual and implementation reviews found no blockers.

Integration owns full verification and native WebView checks. See the [Toolbox guide](../toolbox.md).
