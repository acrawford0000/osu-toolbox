import { invoke, isTauri } from '@tauri-apps/api/core';
import { playback } from '@osu-toolbox/ui';

export type SourceChoice = { kind: 'stable' | 'lazer'; customSongs: boolean };
export type Source = SourceChoice & {
  id: string;
  path: string;
  songsPath: string | null;
  scoreDestination?: boolean;
  available: boolean;
};
export type DetectedSource = Pick<Source, 'id' | 'kind' | 'path'> & { added: boolean };

export const folders = isTauri()
  ? {
      sources: () => invoke<Source[]>('score_sources'),
      detect: () => invoke<DetectedSource[]>('score_detect_sources'),
      addDetected: (id: string) => invoke<boolean>('score_add_detected', { id }),
      add: ({ kind, customSongs }: SourceChoice) =>
        invoke<boolean>('score_add_source', { kind, customSongs }),
      remove: (id: string) => invoke<void>('score_remove_source', { id }),
    }
  : undefined;

// Paths exist only in the mounted settings screen. Native code selects and validates every grant.
export class FolderEditor {
  readonly desktop = folders;
  sources = $state.raw<Source[]>([]);
  detected = $state.raw<DetectedSource[]>();
  sourceError = $state(false);
  sourceRevision = -1;
  private sourceRequest = 0;

  busy = $state('');
  message = $state('');
  error = $state('');
  private disposed = false;
  dispose() {
    this.disposed = true;
  }
  private async run(title: string, task: () => Promise<void>) {
    if (this.busy) return;
    this.busy = title;
    this.message = this.error = '';
    try {
      await task();
    } catch (error) {
      this.error =
        typeof error === 'string' ? error : 'Could not change your game installations. Try again.';
    } finally {
      this.busy = '';
    }
  }
  async refreshSources() {
    if (!this.desktop) return;
    const request = ++this.sourceRequest;
    this.sourceRevision = playback.revision;
    try {
      const sources = await this.desktop.sources();
      if (request !== this.sourceRequest || this.disposed) return;
      this.sourceError = false;
      this.sources = sources;
      this.detected = this.detected?.map((item) => ({
        ...item,
        added: sources.some(({ id }) => id === item.id),
      }));
    } catch {
      if (request === this.sourceRequest) this.sourceError = true;
    }
  }
  detect() {
    return this.run('Looking for installations', async () => {
      if (!this.desktop) return;
      this.detected = undefined;
      try {
        this.detected = await this.desktop.detect();
      } catch {
        this.error =
          'Could not detect installations. Try again or use Add installation to choose a folder.';
      }
    });
  }
  add(choice: SourceChoice | { id: string }) {
    const detected = 'id' in choice;
    return this.run(detected ? 'Adding installation' : 'Choosing installation', async () => {
      if (!this.desktop) return;
      const added = detected
        ? await this.desktop.addDetected(choice.id)
        : await this.desktop.add(choice);
      if (!added && !detected) return;
      if (added) {
        playback.invalidate();
        window.dispatchEvent(new Event('toolbox-check-scores'));
      }
      await this.refreshSources();
      this.message = added
        ? 'Installation saved for all Toolbox apps.'
        : 'This folder was not added. Detect installations again or choose the folder manually.';
    });
  }
  remove(id: string) {
    return this.run('Removing installation', async () => {
      if (!this.desktop) return;
      await this.desktop.remove(id);
      playback.invalidate();
      await this.refreshSources();
      this.message = 'Installation removed. Imported scores were kept.';
    });
  }
}
