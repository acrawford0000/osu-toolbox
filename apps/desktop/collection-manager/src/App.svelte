<script lang="ts">
  import { tick } from 'svelte';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-collection-manager';
  import ReplayViewer, { returnFromViewer } from '@osu-toolbox/module-replay-viewer';
  import { collectionManager, music, viewer } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
  let watch = $state<{ revision: string }>();
  async function preview(revision: string) {
    watch = { revision };
    location.hash = '#playback';
  }
  let watching = $state(false);
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);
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
  <Program manager={collectionManager} visible={!watching} {preview} />
  <ReplayViewer
    visible={watching}
    {viewer}
    {watch}
    returnToCollections={() => returnFromViewer('')}
  />
</UpdateHost>
