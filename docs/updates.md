# Desktop app updates

Open Settings in Toolbox, Score Explorer or Chart to check the current app or change the policy for all three apps. An embedded Score Explorer or Chart updates with Toolbox. Each standalone app checks its own feed.

## What happens after you choose a mode

| Mode        | On launch and daily while open | Download                                                  |
| ----------- | ------------------------------ | --------------------------------------------------------- |
| Automatic   | Check GitHub Releases          | Download and verify on an unrestricted Windows connection |
| Notify only | Check GitHub Releases          | Wait for your choice                                      |
| Manual      | No background check            | Check and download on request                             |

The first registered Windows installation starts with an explanation of Automatic. Background checks wait for your choice. On a metered, roaming, restricted or unknown connection, Automatic still allows an explicit download. **Cancel download** stops the current transfer. **Later** leaves the verified file available. You can discard it in Settings.

**Restart and update** opens the installer and relaunches the app. **Update when I close** installs without reopening. Remembering the choice applies to verified updates for all installed apps. Skipping this close leaves the remembered preference in place. Switching to Manual clears the remembered choice. If an import, calculation, profile migration, other conflicting work or another instance blocks installation, the app stays open and explains how to retry. Closing again skips this attempt.

Portable copies, unregistered builds, unsigned builds without an updater public key and other operating systems start in Manual. They can check for releases or use Notify only. They interpret an existing Automatic choice as Notify only. Download the correct archive from [GitHub Releases](https://github.com/acrawford0000/osu-toolbox/releases/latest) and extract it into a fresh folder. A missing public feed is reported as unavailable.

## Native boundary

All three hosts call [configure](../packages/api-bridge/src/updates.rs) and register the same typed commands through `with_connection!`. Only the main window can subscribe and unsubscribe from events. The webview has no direct updater, execute, opener or filesystem permission. It never supplies an installer URL, filename, key or command line. Checks contact GitHub over HTTPS without game data or osu! credentials.

- `toolbox_storage::shared_home` isolates development and release profiles. `updates-v1/preferences.json` holds a single policy for the current OS user. Each product has a separate staging directory beneath `updates-v1`. Settings and staged files use same-directory replacement. Installer metadata commits last.
- A registered install requires Windows x64, a Tauri NSIS bundle, a matching per-user uninstall location and executable, and a public key injected at build time. The release identity must match an allowlisted identifier, product name and manifest. Network reads cap manifests at 128 KiB and setups at 256 MiB. Notes are plain text, limited to 4,000 characters.
- The implementation adapts the original [Score Explorer updater](https://github.com/acrawford0000/osu-score-explorer/blob/c14d9e3abf2618193c6b4d8970cfc57119f0ccc6/src-tauri/src/desktop/updates.rs) and [packaging checks](https://github.com/acrawford0000/osu-score-explorer/blob/c14d9e3abf2618193c6b4d8970cfc57119f0ccc6/scripts/verify-update.cjs) under GPL-3.0-only. [Tauri updater 2.14.1](https://docs.rs/tauri-plugin-updater/2.14.1/tauri_plugin_updater/struct.Updater.html#method.restore_update) handles target selection, version comparison and offline restoration. Requests use a bounded streaming client. Only newer stable versions and the exact product-specific installer URL and signed filename qualify. [Tauri verifies the installer bytes and version](https://docs.rs/tauri-plugin-updater/2.14.1/tauri_plugin_updater/struct.Update.html#method.verify) before staging, on restore and again at launch. Release notes and availability metadata alone do not authenticate an installer.
- Installation takes the process activity lock, the shared profile bootstrap and job locks, and the app's staging and instance locks. An idle window of a different app can stay open. A failed install clears the pending close action and emits `update-blocked`.

## Preparing a Windows release

For a unified Toolbox run, supply only the Toolbox inputs and append `--toolbox-only` to each `configure`, `prepare` and `verify` command below. This is the mode exercised by the automated signing test. The original multi-product procedure remains available for maintaining older installations. It requires all three inputs. Keep feed identities distinct and review existing users’ upgrade paths before changing any published feed.

The checked-in configurations intentionally have empty public keys. [The release helper](../tooling/updates.mjs) works offline and never publishes, signs or reads a private key. Use a separate, securely backed-up Tauri signing key for each app. Keep signing secrets outside the checkout, logs and distribution directory. The helper rejects duplicate keys and the prior Score Explorer key. Preserve each release key across versions so existing installations can verify the next one.

| Host           | Binary and file prefix       | Feed asset                        |
| -------------- | ---------------------------- | --------------------------------- |
| Toolbox        | `osu-toolbox`                | `osu-toolbox.json`                |
| Score Explorer | `osu-toolbox-score-explorer` | `osu-toolbox-score-explorer.json` |
| Chart          | `osu-toolbox-chart`          | `osu-toolbox-chart.json`          |

1. Set each host's `package.json` and `src-tauri/Cargo.toml` to its intended stable version. Put the three Tauri **public** key files named `<prefix>.pub` in a public-key directory. Create a separate empty overlay directory. Run `node tooling/updates.mjs configure <public-key-directory> <overlay-directory>` from the project root.
2. Build each app on Windows x64 using its own overlay. For example, `pnpm --filter @osu-toolbox/toolbox tauri build --bundles nsis --config C:\release\overlays\osu-toolbox.config.json`. Use the corresponding filter and overlay for each standalone host. Preserve the default per-user NSIS registration and binary name. Check the installed binary, registration and displayed version in an isolated test account.
3. Put final installers in a separate assets directory as `<prefix>-<version>-windows-x64-setup.exe`. Finish any Windows code signing first. Use the installed Tauri CLI's `signer sign --app-version <version> <final-setup-path>` with the matching private-key path and password supplied through the secure signing environment. Keep its adjacent `.exe.sig` and a short plain-text `<prefix>.md` notes file beside each setup.
4. Run `node tooling/updates.mjs prepare <overlay-directory> <assets-directory>` to check all three signatures, signed filenames and versions and write the three manifests. Run `node tooling/updates.mjs verify <overlay-directory> <assets-directory>` to recompute and compare them. Neither command installs a package. These checks cannot determine whether the correct executable was bundled or the expected public key was embedded.
5. Every latest stable GitHub release must include **all three feed assets**. Each feed references the corresponding immutable installer asset under `releases/download/v<version>/`. When only one app advances, carry forward the other feeds with their original versioned links and keep those earlier releases available. Include the corresponding portable archives for manual users.

## Checks before distribution

Run `cargo test --locked -p api-bridge` for synthetic storage, lock, signed payload and tampering tests. Run `node --test tooling/updates.test.mjs` for a disposable, offline Toolbox signing round trip with the project Tauri CLI. Neither suite launches an installer. Before a public rollout, also test a genuine upgrade from the previous installed version, both restart choices, metered deferral, cancellation, installation during a shared job, and portable fallback on Windows. Confirm downloads from the final public feeds match the verified assets.
