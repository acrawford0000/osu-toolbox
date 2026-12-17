import { createContext } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

type Mode = 'automatic' | 'notify' | 'manual';
type Release = { version: string; notes: string; ready: boolean };
type Preferences = { mode: Mode; always: boolean; configured: boolean };
type Startup = Preferences & {
  installed: boolean;
  enabled: boolean;
  version: string;
  release: Release | null;
  warning: string | null;
};
const message = (reason: unknown) =>
  typeof reason === 'string' ? reason : 'Could not contact the updater. Try again later.';

// One controller per desktop window, independent of which tool or settings page is mounted.
export class UpdateSession {
  settingsOpen = $state(false);
  enabled = $state(false);
  installed = $state(false);
  version = $state('');
  mode = $state<Mode>('manual');
  always = $state(false);
  scheduled = $state(false);
  dismissed = $state(false);
  notice = $state(false);
  release = $state.raw<Release | null>(null);
  action = $state('');
  checked = $state(false);
  error = $state('');
  blocked = $state(false);
  limited = $state(false);
  downloading = $state(false);
  cancelling = $state(false);
  private stopped = false;
  private skipClose = false;
  private saving = false;
  private listening = false;
  private request = 0;

  get visible() {
    return this.blocked || (!this.dismissed && (this.notice || !!this.release));
  }
  get headline() {
    if (this.action) return this.action;
    if (this.scheduled) return 'Will update when you close this app';
    if (this.release?.ready) return 'Verified and ready to install';
    if (this.release) return 'Update available';
    return this.checked ? 'You’re up to date' : '';
  }
  start() {
    const timer = window.setInterval(
      () => void this.refresh().then(() => this.check(true)),
      24 * 60 * 60 * 1000,
    );
    const events = listen<string>('update-blocked', ({ payload }) => {
      this.scheduled = false;
      this.dismissed = false;
      this.blocked = true;
      this.skipClose = true;
      this.action = '';
      this.error = payload + ' You can also close now without updating.';
      document.getElementById('main')?.scrollIntoView({ block: 'start' });
    })
      .then((unlisten) => {
        this.listening = true;
        return unlisten;
      })
      .catch(() => undefined);
    void events.then(() => {
      if (!this.stopped) void this.initialize();
    });
    return () => {
      this.stopped = true;
      window.clearInterval(timer);
      void events.then((stop) => stop?.());
    };
  }

  private async initialize() {
    try {
      const initial = await invoke<Startup>('update_startup');
      if (this.stopped) return;
      this.installed = initial.installed;
      this.enabled = initial.enabled;
      this.version = initial.version;
      this.mode = initial.mode;
      this.always = initial.always;
      this.release = initial.release;
      this.error = initial.warning ?? '';
      if (initial.installed && !this.listening) {
        this.installed = false;
        this.mode = initial.mode === 'automatic' ? 'notify' : initial.mode;
        this.release = null;
        this.always = false;
        this.error =
          'Restart the app to enable installer notifications. You can still check GitHub Releases.';
        return;
      }
      this.notice = initial.installed && !initial.configured && !this.release && !this.error;
      if (!this.error && this.release?.ready && this.always) await this.schedule(true, true);
      else if (!this.error && !this.release && !this.notice) await this.check(true);
    } catch (reason) {
      this.error = message(reason);
    }
  }
  async refresh() {
    if (!this.enabled || this.saving || this.stopped) return;
    const request = ++this.request;
    try {
      const prefs = await invoke<Preferences>('update_preferences');
      if (this.stopped || request !== this.request || !prefs.configured) return;
      const oldAlways = this.always;
      this.mode = prefs.mode;
      this.always = prefs.always;
      this.notice = false;
      if (this.downloading && this.mode === 'manual') await this.cancel();
      if (this.release?.ready && oldAlways !== this.always && !this.skipClose)
        await this.schedule(this.always, true);
    } catch (reason) {
      this.error = message(reason);
    }
  }

  async save(mode: string, always = this.always) {
    if (this.saving || (mode !== 'manual' && mode !== 'notify' && mode !== 'automatic'))
      return false;
    this.request++;
    this.saving = true;
    this.error = '';
    try {
      await invoke('save_update_preferences', { mode, always });
      this.mode = mode;
      this.always = always;
      this.notice = false;
      return true;
    } catch (reason) {
      this.error = message(reason);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async changeMode(next: string) {
    if (!(await this.save(next, next === 'manual' ? false : this.always))) return;
    if (this.downloading) await this.cancel();
    else if (next === 'manual' && this.scheduled) await this.schedule(false);
    else if (next !== 'manual') await this.check();
  }

  async setAlways(next: boolean) {
    if ((await this.save(this.mode, next)) && this.release?.ready) await this.schedule(next, true);
  }

  async check(background = false) {
    if (
      !this.enabled ||
      this.action ||
      this.release?.ready ||
      (background && (this.mode === 'manual' || this.notice))
    )
      return;
    this.action = 'Checking…';
    this.error = '';
    this.limited = this.checked = false;
    const previous = this.release?.version;
    try {
      this.release = await invoke<Release | null>('check_update', { background });
      this.checked = true;
      if (!background || this.release?.version !== previous) this.dismissed = false;
    } catch (reason) {
      this.error = message(reason);
    } finally {
      this.action = '';
    }
    if (
      !this.notice &&
      this.checked &&
      this.installed &&
      this.mode === 'automatic' &&
      this.release &&
      !this.dismissed
    )
      await this.download(true);
  }

  async download(automatic = false) {
    if (this.action || !this.installed || !this.release || this.release.ready) return;
    this.downloading = true;
    this.cancelling = false;
    this.action = 'Downloading and verifying…';
    this.error = '';
    try {
      const result = await invoke<Release | null>('download_update', { automatic });
      if (this.cancelling) {
        if (result) await this.discard();
        return;
      }
      this.limited = !result;
      if (result) {
        this.release = result;
        this.dismissed = false;
        this.skipClose = false;
      }
    } catch (reason) {
      if (!this.cancelling) this.error = message(reason);
    } finally {
      this.downloading = this.cancelling = false;
      this.action = '';
    }
    if (this.release?.ready && this.always) await this.schedule(true, true);
  }

  async cancel() {
    this.cancelling = true;
    try {
      await invoke('cancel_update_download');
    } catch (reason) {
      this.cancelling = false;
      this.error = message(reason);
    }
  }

  async schedule(scheduled: boolean, automatic = false) {
    if (this.action) return;
    this.action = 'Saving…';
    this.error = '';
    try {
      await invoke('schedule_update', { scheduled, automatic });
      this.scheduled = scheduled;
      this.skipClose = !scheduled;
      this.blocked = this.dismissed = false;
    } catch (reason) {
      this.error = message(reason);
    } finally {
      this.action = '';
    }
  }

  async later() {
    if (this.scheduled) await this.schedule(false);
    if (!this.scheduled) {
      this.blocked = false;
      this.dismissed = true;
    }
  }
  async discard() {
    try {
      await invoke('discard_update');
      this.release = null;
      this.scheduled = this.checked = this.blocked = false;
      this.dismissed = true;
      this.error = '';
    } catch (reason) {
      this.error = message(reason);
    }
  }
  async restart() {
    if (this.action) return;
    this.action = 'Preparing to restart…';
    this.error = '';
    try {
      await invoke('restart_and_update');
    } catch (reason) {
      this.action = '';
      this.error = message(reason);
    }
  }
  async openReleases() {
    try {
      await invoke('open_releases');
    } catch {
      this.error = 'Visit github.com/acrawford0000/osu-toolbox/releases in your browser.';
    }
  }
}
export const [getUpdates, setUpdates, hasUpdates] = createContext<UpdateSession>();
