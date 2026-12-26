<script lang="ts">
  import { tick } from 'svelte';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-replay-manager';
  import ReplayViewer, { returnFromViewer } from '@osu-toolbox/module-replay-viewer';
  import { replayManager, selectedRecording, music, viewer } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';

  playback.configure(music);
  let watch = $state.raw<ReturnType<typeof selectedRecording>>();
  // A standalone Viewer visit gets its own navigation entry. Only the
  // route is public. The selected copy stays in the current window.
  let watching = $state(false);
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);

  async function preview(key: string, copy: string) {
    watch = selectedRecording(key, copy);
    location.hash = '#playback';
  }

  async function navigate() {
    watching = location.hash === '#playback' && !!watch;
    if (!watching) return;
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
</script>

<svelte:window onhashchange={navigate} />

<UpdateHost>
  <Program manager={replayManager} visible={!watching} {preview} />
  <ReplayViewer visible={watching} {viewer} {watch} returnToManager={() => returnFromViewer('')} />
</UpdateHost>
