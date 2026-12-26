<script lang="ts">
  import { tick } from 'svelte';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-score-downloader';
  import ReplayViewer, { returnFromViewer } from '@osu-toolbox/module-replay-viewer';
  import { viewer, music, downloader } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
  let watch = $state<{ id: string; url: string }>();
  let watching = $state(false);
  if (location.hash) history.replaceState(null, '', location.pathname + location.search);
  let scoresTop = 0;
  async function navigate() {
    if (!watching) scoresTop = window.scrollY;
    watching = location.hash === '#playback' && !!watch;
    await tick();
    if (watching) document.getElementById('main')?.focus({ preventScroll: true });
    window.scrollTo(0, watching ? 0 : scoresTop);
  }
</script>

<svelte:window onhashchange={navigate} />

<UpdateHost>
  <Program
    {downloader}
    visible={!watching}
    watchReplay={(id) => {
      watch = { id, url: 'https://osu.ppy.sh/scores/' + id };
      location.hash = '#playback';
    }}
  />
  <ReplayViewer visible={watching} {viewer} {watch} returnToScores={() => returnFromViewer('')} />
</UpdateHost>
