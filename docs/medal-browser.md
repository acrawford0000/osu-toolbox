# Medal Browser

Open **Medal Browser** from Toolbox or start **osu! Medal Browser** on its own. Neither path requires an osu! installation. The app never scans or writes game files.

## Find a medal

1. Choose **Download catalog** once while online. This explicit request to [Osekai Inex](https://github.com/Osekai/legacy-api-docs/wiki/Medals) saves public names, categories, modes and hints locally. The app ships without a catalog. If the first download fails, retry when connected.
2. Press **/** to search names, hints, categories or modes. Filter by category, status or ruleset. Each ruleset includes medals marked **Any**. With saved progress, choose **Newest earned** or **Oldest earned** to order by award time. Unearned medals follow in catalog order. **Reset filters** restores catalog order and clears the filters and query. The summary counts the saved catalog. The match count describes the current search.
3. In **List**, choose a row to read its hint and see the external reference. **Gallery** opens a side inspector, stacked at smaller widths. Enter opens details and Escape returns to the result. The top switch keeps the selected medal in view when page sizes differ. Each host remembers its own view across launches, initially List.
4. **Open Osekai Inex** opens the [medals index](https://inex.osekai.net/medals) in the system browser. It can reveal solutions. The app sends no search text, selected player or credentials to that link. Official medal pictures appear in both views and in details. A category icon appears if a picture is missing.

## Pictures and offline use

Opening Medal Browser or downloading a catalog starts a background check for missing pictures. It uses anonymous requests to the [official osu! static host](https://assets.ppy.sh/medals/web/osu-combo-500.png) in catalog order. Neither the username, search terms nor earned status are sent. The CDN can see the requesting IP address. The Toolbox launcher alone does not fetch pictures. No artwork ships inside the app.

Older snapshots without picture names keep all text and progress offline. Choose **Refresh catalog** once to get picture names from Osekai. The app then fills missing pictures automatically. A failed image does not remove a hint, change progress or prevent browsing. **Retry pictures** tries the gaps again. Closing the view stops scheduling more work. Another host can use pictures saved by the first. If storage is full, a validated download may be displayed for the current session only.

## Track a player

Choose **Set username**, save the default osu! username in **Global Settings** and choose **Back to medals**. Set up the optional [shared connection](shared-api.md) there to use **Refresh progress**. The shared default name identifies the player to look up. It does not authenticate them. Lookup is explicit and sends that name to osu! using the native connection.

A complete response supplies earned IDs and timestamps. Dates are shown in UTC, saved times in local time. Remaining counts use only the saved catalog. An award outside the catalog is reported separately. Refresh the catalog if medals were added. A confirmed empty list means zero earned. Missing progress leaves status unknown and disables progress filtering. A medal marked Remaining may have client-specific conditions or no longer be obtainable.

**Newly earned** compares a successful refresh with the last known awards for that numeric account. A saved snapshot can supply the baseline. With no baseline the first lookup simply saves progress. Choose the new medal count to clear conflicting filters and see the additions in List or Gallery. Choose it again to leave the filter. The Status menu also lets you narrow a search to newly earned medals. If some awards are outside the catalog, **new in catalog** counts only those you can inspect. Refresh the catalog to see missing entries when available.

The comparison works offline after refresh and lasts in the current window until the next successful refresh or a different saved snapshot loads. Restarting uses saved progress as a fresh baseline. A rename can carry the comparison across names if that account was already loaded in this window. On a cold start the local cache can only look up the configured name. No extra player history is written to disk.

A failed refresh keeps the last good snapshot and its timestamp. Check the connection, username or rate-limit message and retry. A renamed account needs its current name. A conflicting account ID or missing previously recorded award blocks replacement. A stale offline snapshot cannot establish current ownership of a reused name.

**Local privacy.** Snapshots are shared between the two hosts for the same OS user. Changing or clearing the name hides the previous player’s medals. Clearing a name or forgetting API credentials does not erase saved progress. Returning to that name restores its snapshot. The filename hash is for safe lookup. The file contains a readable username, numeric account ID, earned IDs, dates and save time. Avoid shared OS accounts if this matters.

## Find plays near an award

In Toolbox, inspect an earned medal in List or Gallery and choose **View nearby plays**. [Score Explorer](score-explorer.md#nearby-plays) shows local candidates for the saved player, initially 15 minutes either side of the award. Check the username and osu! ID. Use **Time before and after** to narrow or widen the UTC interval across dates. Some medals depend on several plays. Timing alone cannot tell you which map earned a medal.

**Back to medal** or browser Back restores your filtered selection. If the award time or account is unavailable, refresh progress. Standalone Medal Browser keeps its existing details and external reference.

## Design and data ownership

Dalton approved B as the default List and A as the selectable Gallery. The [working brief](briefs/medal-browser.md) identifies the reference images. Both use [shared controls](../DESIGN_SYSTEM.md), the same feature in [modules/medal-browser](../modules/medal-browser/src/Program.svelte) and one AppShell per visible app. Only Toolbox has launcher navigation. The shared username field accepts optional focus on first successful load. The host-local preference key is `medal-browser.view.v1`. Search, filter and selection are session state.

- [osekai](../crates/osekai/src/lib.rs) posts to the fixed HTTPS endpoint, follows no redirects and caps responses at 2 MiB and 20 seconds. It checks successful responses, mode, text, positive unique IDs, bounded size and retained prior IDs. The initial completeness floor is 353, the number verified on 2026-12-25. The legacy count endpoint returned 352, so it cannot establish completeness. The app derives totals from the validated response.
- [Catalog commands](../packages/api-bridge/src/medals.rs) retain only the public projection with a Unix timestamp in `medals-catalog-v1.json`. The full response can include first achievers and solutions, which are discarded. The optional picture name must be a single case-sensitive PNG basename. No third-party OAuth, embedded comments or ranking requests.
- [OsuApi::user_medals](../crates/osu-api/src/http/user.rs) projects [Get User](https://osu.ppy.sh/docs/#get-user) into a checked player ID, name and up to 4,096 distinct dated awards. [Progress commands](../packages/api-bridge/src/medal_progress.rs) read the shared username before and after lookup, reject mismatches and store at most 384 KiB per player in `medal-progress-v1-<SHA256 of ASCII lowercase name>.json`. No secrets leave the shared client.
- Both caches use the [shared home](../crates/toolbox-storage/src/lib.rs), per-operation locks and atomic replacement. Development and production data are separate. A valid refresh repairs malformed snapshots. Catalog and progress refresh independently. Only missing artwork is retrieved automatically. Catalog and player refresh remain explicit.
- [Native picture handling](../packages/api-bridge/src/medals/pictures.rs) takes a numeric ID and a download flag. It resolves the name from the validated local catalog, checks it again before writing and stores a separate atomic slot per ID under `medal-pictures-v1` in the shared home. A slot includes its filename to detect replacements. The cache has a 32 MiB budget and supports IDs 1 through 4096. Corrupt entries can be replaced without touching other pictures.
- [The asset client](../crates/osekai/src/artwork.rs) constructs only HTTPS URLs under `assets.ppy.sh/medals/web/`, with no redirect, cookies or authorization. The native client checks status, MIME type, 128 KiB limit, static 8-bit RGB or RGBA PNG data, 16–256 px in each dimension, decoded size, checksums and completion. It strips metadata by encoding the decoded pixels again. The webview receives only validated inline PNGs. Each process allows two downloads and two independent cache workers. Starts are at least 180 ms apart, each request times out after eight seconds and a 429 pauses requests. The [queue](../modules/medal-browser/src/pictures.ts) limits each pass to 400 attempts and pauses after three consecutive transport failures. Individual bad images do not stall the queue.

## Reference and verification

The reference is the [public medals contract](https://github.com/Osekai/legacy-api-docs/wiki/Medals) and [Inex controller at ac53b4e](https://github.com/osekai/inex/blob/ac53b4e1de2d925ee961b25224bfd8b61442e281/site/DataControllers/Medals.php). The endpoint is unversioned. No upstream code, catalog or artwork is distributed. The [privacy notice](https://inex.osekai.net/legal/privacy) covers the service. No separate data redistribution grant was established. Before changing scope, check the current terms, provider schema, attribution and licensing. Verify ID coverage independently before changing the completeness floor or accepting removals.

- Run `pnpm test:affected --spec tests/medal-browser.spec.ts` for both previews. Fixtures cover empty cache, retry, keyboard selection, view persistence, narrow detail, Settings, account changes, same-ID renames, missing catalog entries, date order, all-mode medals and offline errors. Browser tests simulate native commands.
- Run `cargo test --locked -p osekai -p api-bridge -p osu-api -p toolbox-storage` for storage, validation and synthetic player replies. A cache regression must preserve the prior file. For an explicit public provider check, `cargo test --locked -p api-bridge public_catalog_round_trip -- --ignored --nocapture` downloads and reopens the catalog in a temporary directory. It never queries a player.
- To check real public artwork, run `cargo test --locked -p api-bridge public_picture_round_trip -- --ignored --nocapture`. The opt-in test reads the public catalog, checks 12 official images, reopens the cache without a network fetch and repairs one corrupted slot. To reuse the sample in the Playwright artwork tests, set `MEDAL_ART_PREVIEW` to an unused temporary JSON file outside the repository for both commands. Keep generated artwork out of source control. Default tests use synthetic pixels.
- Before release, exercise installed hosts, real credential rotation with a disposable account, both OS themes, zoom and platform webviews. Production packaging, updater registration and signing remain separate work.

## Native search and results

Press `/` to select the query, then Enter to inspect the first match on the page. Escape or Close returns focus to the medal. The match summary counts earned medals across all filtered pages when progress is available. The header still shows catalog totals. The page-size selector offers 9, 12, 24 and 48. Changing size keeps the inspected medal on screen. Switching to Gallery or List resets the size to 9 or 12 respectively.
