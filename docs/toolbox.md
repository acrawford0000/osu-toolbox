# Toolbox Home

## Back and Forward in the Slint preview

Use your mouse’s Back and Forward buttons or **Alt+Left** and **Alt+Right**. Each window remembers up to 64 steps in either direction. Toolbox includes Home, apps, Global Settings and app pages in the same history. A standalone window starts in its own app.

Opening another page after going Back replaces the forward path. Typing in a search field and scrolling update the current entry. In Score Explorer you can return to a filtered page, a report or an open score. Close a confirmation or finish an active operation before navigating away. History lasts until you close the window. It does not undo edits or replay file operations.

In the carousel, use the scroll wheel over the app list or the Up and Down keys to browse. Left moves up one app and Right moves down one. In the search field, Left and Right move the text cursor. Select a row to preview the app. Double-click the row, press Enter or choose Open to launch it. The arrow on a row opens that app directly. Select the screenshot to enlarge it. Press / to search by name or task and Escape to clear the search. The star beside Open adds or removes a favorite.

Tab from **A–Z** to the selected app, its Open arrow and then its screenshot. Shift+Tab retraces those steps without changing the selection. Escape closes the enlarged preview and returns focus to the screenshot. When you remove a favorite by keyboard in the Favorites view, focus moves to the remaining selection or back to search if no apps match.

The carousel is the default. Under **Global Settings → Home layout** choose one of the following.

- **Carousel with app previews** shows a screenshot in the current theme. The carousel scrolls the selected app into the center. You can change direction mid-scroll. The screenshot expands as an app opens and shrinks on return. The system reduced-motion preference skips these transitions.
- **Compact cards by task** groups apps into four collapsible branches. Arrow keys move between cards and branches.
- **Compact cards** shows descriptions and individual Open links in a grid.
- **Four shortcuts** starts with Score Explorer, Replay Viewer, Skin Studio and Mapset Verifier. Select **Edit shortcuts** to choose one to four apps. Number keys 1–4 open the corresponding shortcuts. The other apps appear below in alphabetical order.

All four layouts search the same names, task groups, captions, summaries and descriptions. Press **/** to search. Words can match different fields in any order. For example, **embed markdown** finds Stats Signature in every layout.

On cards and shortcuts, **Escape** clears the search and returns focus to the search box. If nothing matches, **Clear search** does the same. A search temporarily expands matching groups. Clearing it restores the groups you had open. Choose **All apps** to expand every group.

With a search entered, press **Enter** to open the first visible app or **Down** to focus it. Use the arrow keys to move between cards. **Up** from the top row returns to search. On returning to Home, focus goes back to the app link if it is still listed. If you opened an offscreen app by number, Home scrolls just enough to bring its link into view.

The layout, favorites and shortcuts are stored on this device. If local storage is unavailable, changes apply for the current window. Back to Toolbox restores the launcher without clearing an open app’s session. Opening a replay from a filtered app keeps the original launcher search and selection. Back and Forward revisit individual launcher searches and scroll positions in the current window. Reopening an app from Home continues its latest session.

## Global Settings

An unfinished default username stays in this window when you switch apps. On return, Settings checks for changes to the saved name before you can save your edit. Closing or reloading the window discards the draft.

Open **Global Settings → Performance** and select **Show performance overlay**. Use **Customize overlay** to choose metrics and placement. To measure a session, choose a duration, select **Start recording**, use the app and return to Performance to inspect the capture. In Score Explorer, open **Library & settings**.

In Toolbox, **Home layout** sits above the four settings cards. **Game installations** and **App updates** are on the left. On the right, **Default player** shares a card with **osu! API connection** above the **Performance** card. Save a username and manage the API connection independently. Narrow windows stack the cards in keyboard order. Score Explorer puts its score library controls below the shared settings.

### Japanese song titles

Choose **Global Settings → Japanese song titles**. **Original titles** is the default and restores the source spelling. **Prefer supplied romaji** uses a Latin spelling from the map when available. Without one, it tries an offline reading only for titles containing kana. **Prefer estimated romaji** tries the dictionary first. Use it if the supplied title is a translation or is wrong. If neither form is available the original remains visible.

The preference updates other open Toolbox windows that share local storage. It applies to the music player and browser, Score Explorer, Beatmap Explorer, Beatmap Sync, Playstyle Analyzer, Replay Manager and Replay Viewer search. It also covers collection rows, Beatmap Auditor, Mapset Verifier previews, installed PP recommendations and opened Mapping tools copies. Switching keeps the current queue, selection and search. It needs no rescan or dictionary download. It leaves game files, stored names and exports alone. If storage is blocked the choice lasts only in the current window.

Names and titles written only in kanji may have several readings or belong to another language. Without kana, an estimated reading keeps the original alongside it, as in **senbonzakura (千本桜)**. Mixed titles with unsupported scripts keep their original spelling. [Search by either form](search.md#japanese-song-titles) in supported library views.

### Choose beatmap mirrors

In desktop Toolbox, open **Global Settings → Beatmap mirrors** beside Home layout. Check the providers you want to use and move them up or down in priority order. The first enabled provider gets the first attempt. Turn off **Try other enabled mirrors in order** to use only that provider. The list shows known request limits. A provider may redirect a download or obtain files from another service.

**Save mirrors** applies the order to new and resumed downloads. **Cancel** or Escape discards the draft. If another window saved changes, close the dialog and reopen it to review the latest order. You can turn every mirror off and continue using installed maps. To recover a missing set later, enable a provider, save and retry the job.

These settings cover beatmapset downloads for stable and lazer. Official osu! lookups, viewer-only chart recovery and account settings remain separate. Opening or saving the list does not contact a provider.

With catboy.best enabled, **Test connection** contacts its health endpoint without saving changes or downloading a file. A successful check confirms the service responded. Individual mapsets may still be missing or subject to limits. Other providers have no connection test in Toolbox yet.

## Preview assets

The launcher uses offline WebP screenshots of the Toolbox apps with fictional fixtures, including on first use. No user screen, library or account information is captured. System follows the effective light or dark palette. The screenshots do not update with changes to a personal library.

When changing the catalog or palettes, refresh the affected captures in `apps/desktop/toolbox/public/previews`. Call `captureHomePreviews(page, appId)` from [the capture helper](../tooling/home-previews.ts) in a local Playwright script after setting up the fictional fixture in Chromium with reduced motion and scale 1. Review the staged 1440 × 900 screenshots and copy one per concrete palette. For screens that draw colors in script, verify that each preview repainted. Name it after the app route without the hash, a hyphen and the palette key. The Home browser tests check that all combinations decode. Missing artwork falls back to the app illustration and direct navigation.

## Design and verification

The approved Home design uses the app preview carousel (E) as the default, with grouped compact cards (B), compact cards (D) and editable shortcuts (E) from the earlier layout study. The launcher belongs to Toolbox. Standalone apps open directly into their own workspaces.

See [Home browser tests](../tests/home.spec.ts) for theme changes, offline assets, layout persistence, keyboard shortcuts, reduced motion and interrupted transitions. The [shell tests](../tests/foundation.spec.ts) cover accessibility and appearance in light and dark themes. Test the native WebView separately when changing window behavior or bundled asset handling.
