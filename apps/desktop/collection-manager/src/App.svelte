<script lang="ts">
  import { tick } from 'svelte';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-collection-manager';
  import ReplayViewer from '@osu-toolbox/module-replay-viewer';
  import { collectionManager, music, viewer } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
  let watch = $state<{ revision: string }>();
  async function preview(revision: string) {
    watch = { revision };
    await tick();
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
</script>

<UpdateHost>
  <Program manager={collectionManager} visible={!watch} {preview} />
  <ReplayViewer
    visible={!!watch}
    {viewer}
    {watch}
    returnToCollections={() => (watch = undefined)}
  />
</UpdateHost>
