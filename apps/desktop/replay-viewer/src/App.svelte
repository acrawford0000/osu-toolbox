<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-replay-viewer';
  import { viewer, music } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
</script>

<UpdateHost><Program {viewer} /></UpdateHost>
