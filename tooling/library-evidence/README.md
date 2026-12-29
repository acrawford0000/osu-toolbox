# Library comparisons

From the checkout root, run this after building the native debug binary. Install the existing pnpm workspace dependencies and Playwright Chromium first.

```powershell
./tooling/slint-library-check.ps1 -Artwork
```

The command launches local Vite servers and Chromium, then runs the Slint software renderer on Windows. It writes an offline comparison, a JSON summary, the binary hash, individual screenshots and full logs under `.toolbox-work/library-evidence/<run>/`. No installed game library is required.

To save time between builds, capture the reference once. Use the same run name for all three phases. For the light theme, use a separate run name and add `-Light` to each phase.

```powershell
./tooling/slint-library-check.ps1 -Phase Reference -Run score01
./tooling/slint-library-check.ps1 -Phase Native -Run score01 -Artwork
./tooling/slint-library-check.ps1 -Phase Compare -Run score01
```

The browser runs the Tauri frontend from the checkout. Use a new run after changing the reference, and check the source revision before comparing against a release. The Slint host uses a temporary folder registry and synthetic stable scores. Pass `-Binary` to select a different build supporting these workflow flags.

## Checks

1. Compare Score Explorer startup, sample, second page, details, progression, score map, imported and filtered views in standalone and Toolbox at 1440 × 900 and 480 × 800. A missing pair, duplicate details capture, failing workflow or incorrect viewport fails the run.
2. Verify browser and Slint navigation from page two through Progression and Score Map. The native script checks zoom, pan, camera restoration and List paging. The visual checks reject disconnected chart lines and missing map terrain.
3. Check the native importer reads four scores, attaches artwork and narrows the player list to Noa. Browser imports simulate the corresponding response.
4. Add `-Artwork` for native Replay Manager, Collection Manager and Beatmap Explorer page sizes, boundary behavior and cover checks with synthetic beatmaps.
5. Inspect the comparison. Choose Overlay and move the opacity slider between Tauri and Slint. Home and End show each original. Exact pixel matches include text rasterization. Different pixel counts help locate visual changes and do not certify behavior.

Use `-KeepGoing` to collect remaining native cases after a workflow failure. A failed phase blocks the comparison so an older screenshot cannot pass for a fresh capture. Use `-Phase Native -ArtworkOnly` to repeat just the three artwork checks outside the Score Explorer comparison.

The browser log times the Next click through the visible range. Score logs time the synchronous native sample callback in microseconds. These timings have different boundaries. Use the separate runtime benchmark for end-to-end comparisons.

## Preview49 checkpoint

The Windows software-renderer run passed all 28 paired Score Explorer checks at both widths across both hosts. None of the pairs was pixel-identical. The 12 additional artwork views passed the native callback checks, and four Score Map references have no native equivalent. The browser exercised Back and Forward. The Slint workflow clicked the real first card on the second page and sent Escape, then selected Progression programmatically. It does not verify native Back and Forward.

Remaining differences include the Progression chart and zoom, navigation and filter restoration, moving across pages from play details, the available rail destinations and narrow toolbar spacing. The imported-score reference uses simulated responses while the native side scans temporary stable data. The default sort and unknown PP labels in Preview49 predate the subsequent changes to that source.

## Optional installed history check

On Windows add `-LocalScores` to an All or Native run to exercise the installed shared score history. The check needs at least 24 scores. Close any active import first. The Python helper copies the ownership marker, database and committed WAL into a private temporary directory, checks that the originals stayed stable and opens SQLite only on the copy. The executable reads an isolated sandbox and validates navigation and the map without capturing personal scores. The synthetic comparison runs separately. Allow free space for two copies of the database. Run only the installed check with `python tooling/library-evidence/local.py target/debug/toolbox-slint.exe`.

To include installed covers, add `-LocalArtwork` to the PowerShell run or use `python tooling/library-evidence/local.py target/debug/toolbox-slint.exe --artwork`. This also stages the shared beatmap catalog and its folder registry in the sandbox. The app reads backgrounds through its existing approved folders and requires a cover to load on the second page. This check needs matching local beatmaps and space for two temporary copies of the catalog. It never contributes images to the comparison.
