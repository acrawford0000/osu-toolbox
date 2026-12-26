<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-beatmap-auditor';
  import { auditor, music } from '@osu-toolbox/score-bridge';
  import { playback } from '@osu-toolbox/ui';
  playback.configure(music);
</script>

<UpdateHost><Program {auditor} /></UpdateHost>
