# One osu! connection across Toolbox apps

In Toolbox, open **Global Settings**. In Score Explorer, open **Library & settings**. Enter an osu! OAuth client ID and client secret once and choose **Connect**. This is a client-credentials connection for the [public osu! API](https://osu.ppy.sh/docs/#authentication). It does not sign into a player's account. The original apps' credentials stay where they are.

Tournament Client offers a separate **Connect as referee** action. After confirmation the [official referee hub](https://ppy.sh/osu-server-spectator/referee-hub-api.html) uses the saved client with `delegate multiplayer.write_manage` to act as its owning osu! account. Use a client you own. Room assignment is separate. This scoped token stays in native memory. Other public lookups retain their own token. Stable chat commands and spectating without referee controls require no Toolbox grant.

The native hosts use one OS credential store entry for the current OS user. The desktop apps also share approved game folders. Toolbox and Score Explorer use [one shared history](shared-score-storage.md). Theme preferences and other selected files remain local to each host. A locked store or a failed connection leaves offline workflows available. **Disconnect** keeps the saved details disabled. **Forget** removes them for all apps. A failed replacement leaves the existing connection intact. A fresh process can have an enabled saved connection before obtaining its first token.

## Adding a consumer

1. Run `pnpm capability osu-api`. Reuse [OsuApi](../crates/osu-api/src/lib.rs) and add typed operations to that client for official osu! requests. Keep tokens, hostnames and HTTP policy native. Never forward the bearer token to another service.
2. Keep the generator's `api_bridge::with_connection![...]` registration. Expose only the commands your app needs. Use the settings component exported by `@osu-toolbox/api-bridge/settings` in a single settings location. Both existing desktop hosts demonstrate the integration.
3. The masked field submits the secret only on explicit connection. Never return it to JavaScript or retain it in web storage, SQLite, fixtures, telemetry or logs. Every process checks shared storage before using its cached token. Disconnecting or replacing affects subsequent requests. It cannot cancel requests already in flight.
4. Keep online operations optional and user initiated. Test the enabled, disabled, unknown, offline and locked cases. Use loopback and in-memory credentials in automated tests. Exercise rotation between separately installed hosts with a disposable account before release.

Pacing and HTTP 429 backoff operate within a process. Simultaneous installs have no global quota coordinator yet. See the [roadmap](../TODO.md).
