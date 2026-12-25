<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-score-downloader';
  import ReplayViewer from '@osu-toolbox/module-replay-viewer';
  import { viewer, music, downloader } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
  let watch = $state<{ id: string; url: string }>();
</script>

<UpdateHost>
  <Program
    {downloader}
    visible={!watch}
    watchReplay={(id) => (watch = { id, url: 'https://osu.ppy.sh/scores/' + id })}
  />
  <ReplayViewer visible={!!watch} {viewer} {watch} returnToScores={() => (watch = undefined)} />
</UpdateHost>
