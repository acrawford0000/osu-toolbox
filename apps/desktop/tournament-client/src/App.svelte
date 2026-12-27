<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import { viewer, music } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  import Program from '@osu-toolbox/module-tournament-client';
  playback.configure(music);
</script>

<UpdateHost><Program {viewer} popout={viewer.popout} /></UpdateHost>
