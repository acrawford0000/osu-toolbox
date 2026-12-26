# Medal Browser

Open **Medal Browser** from Toolbox or start **osu! Medal Browser** on its own. Neither path requires an osu! installation. The app never scans or writes game files.

## Find a medal

1. Choose **Download catalog** once while online. This explicit request to [Osekai Inex](https://github.com/Osekai/legacy-api-docs/wiki/Medals) saves public names, categories, modes and hints locally. The app ships without a catalog. If the first download fails, retry when connected.
2. Press **/** to search names, hints, categories or modes. Filter by category or status. **Reset filters** clears both filters and the query. The summary counts the saved catalog. The match count describes the current search.
3. In **List**, choose a row to read its hint and see the external reference. **Gallery** opens a side inspector, stacked at smaller widths. Enter opens details and Escape returns to the result. The top switch keeps the selected medal in view when page sizes differ. Each host remembers its own view across launches, initially List.
4. **Open Osekai Inex** opens the [medals index](https://inex.osekai.net/medals) in the system browser. It can reveal solutions. The app sends no search text, selected player or credentials to that link. Category icons stand in for medal artwork.

## Track a player

Choose **Set username**, save the default osu! username in **Global Settings** and choose **Back to medals**. Set up the optional [shared connection](shared-api.md) there to use **Refresh progress**. The shared default name identifies the player to look up. It does not authenticate them. Lookup is explicit and sends that name to osu! using the native connection.

A complete response supplies earned IDs and timestamps. Dates are shown in UTC, saved times in local time. Remaining counts use only the saved catalog. An award outside the catalog is reported separately. Refresh the catalog if medals were added. A confirmed empty list means zero earned. Missing progress leaves status unknown and disables progress filtering. A medal marked Remaining may have client-specific conditions or no longer be obtainable.

A failed refresh keeps the last good snapshot and its timestamp. Check the connection, username or rate-limit message and retry. A renamed account needs its current name. A conflicting account ID or missing previously recorded award blocks replacement. A stale offline snapshot cannot establish current ownership of a reused name.

**Local privacy.** Snapshots are shared between the two hosts for the same OS user. Changing or clearing the name hides the previous player’s medals. Clearing a name or forgetting API credentials does not erase saved progress. Returning to that name restores its snapshot. The filename hash is for safe lookup. The file contains a readable username, numeric account ID, earned IDs, dates and save time. Avoid shared OS accounts if this matters.

## Design and data ownership

Dalton approved B as the default List and A as the selectable Gallery. The [working brief](briefs/medal-browser.md) identifies the reference images. Both use [shared controls](../DESIGN_SYSTEM.md), the same feature in [modules/medal-browser](../modules/medal-browser/src/Program.svelte) and one AppShell per visible app. Only Toolbox has launcher navigation. The shared username field accepts optional focus on first successful load. The host-local preference key is `medal-browser.view.v1`. Search, filter and selection are session state.

- [osekai](../crates/osekai/src/lib.rs) posts to the fixed HTTPS endpoint, follows no redirects and caps responses at 2 MiB and 20 seconds. It checks successful responses, mode, text, positive unique IDs, bounded size and retained prior IDs. The initial completeness floor is 353, the number verified on 2026-12-25. The legacy count endpoint returned 352, so it cannot establish completeness. The app derives totals from the validated response.
- [Catalog commands](../packages/api-bridge/src/medals.rs) retain only the public projection with a Unix timestamp in `medals-catalog-v1.json`. The full response can include first achievers and solutions, which are discarded. No remote image assets, third-party OAuth, embedded comments or ranking requests.
- [OsuApi::user_medals](../crates/osu-api/src/http/user.rs) projects [Get User](https://osu.ppy.sh/docs/#get-user) into a checked player ID, name and up to 4,096 distinct dated awards. [Progress commands](../packages/api-bridge/src/medal_progress.rs) read the shared username before and after lookup, reject mismatches and store at most 384 KiB per player in `medal-progress-v1-<SHA256 of ASCII lowercase name>.json`. No secrets leave the shared client.
- Both caches use the [shared home](../crates/toolbox-storage/src/lib.rs), per-operation locks and atomic replacement. Development and production data are separate. A valid refresh repairs malformed snapshots. Catalog and progress refresh independently. A missing cache never causes automatic network access.

## Reference and verification

The reference is the [public medals contract](https://github.com/Osekai/legacy-api-docs/wiki/Medals) and [Inex controller at ac53b4e](https://github.com/osekai/inex/blob/ac53b4e1de2d925ee961b25224bfd8b61442e281/site/DataControllers/Medals.php). The endpoint is unversioned. No upstream code, catalog or artwork is distributed. The [privacy notice](https://inex.osekai.net/legal/privacy) covers the service. No separate data redistribution grant was established. Before changing scope, check the current terms, provider schema, attribution and licensing. Verify ID coverage independently before changing the completeness floor or accepting removals.

- Run `pnpm test:affected --spec tests/medal-browser.spec.ts` for both previews. Fixtures cover empty cache, retry, keyboard selection, view persistence, narrow detail, Settings, account changes and offline errors. Browser tests simulate native commands.
- Run `cargo test --locked -p osekai -p api-bridge -p osu-api -p toolbox-storage` for storage, validation and synthetic player replies. A cache regression must preserve the prior file. For an explicit public provider check, `cargo test --locked -p api-bridge public_catalog_round_trip -- --ignored --nocapture` downloads and reopens the catalog in a temporary directory. It never queries a player.
- Before release, exercise installed hosts, real credential rotation with a disposable account, both OS themes, zoom and platform webviews. Production packaging, updater registration and signing remain separate work.
