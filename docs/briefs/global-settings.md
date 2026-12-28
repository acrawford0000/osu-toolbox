# Global Settings working brief

**Stage** Integration handoff · **Owner** Shared settings

## Goal and scope

Keep the Performance checkbox visible on entry with four installations at 1920×1040. Preserve keyboard access, standalone navigation, username focus, scan results and independent player and API forms.

## Design decision

The user approved the four-card layout recorded in the Global Settings roadmap. Toolbox keeps Home layout above the grid. The first row pairs Game installations with a shared card for Default player and osu! API connection. Each form has its own heading, validation and submit action. App updates and Performance share the second row. The overlay, customization and profiler stay in the Performance column.

The shared two-column layout stacks in reading order on narrow screens. Score Explorer supplies its installation editor to the shared grid and renders the library and player management controls afterward. The API form stays disabled during the initial status check to preserve room for scroll restoration.

## Integration checks

The [settings tests](../../tests/global-settings.spec.ts) check Toolbox, Chart and Score Explorer with four synthetic installations at 1920×1040. They cover card order, the overlay and recording controls before scrolling, the expanded overlay editor at 320 px, and keyboard access with one installation at 1280×720, 1200×860 and 1920×1080.

Integration owns full verification and native WebView checks. See the [Toolbox guide](../toolbox.md).

## Native Slint migration

The user approved the released design across both hosts and waived alternate designs. Preserve the four cards, installation-specific song paths and separate validation of player and account changes. Verify account actions with disposable credentials only. At dd7fdd9 the native host has theme and layout controls, folder registration and explicit API actions. Updater parity and the four-installation visibility check are pending. See [integration checks](../slint-port.md).
