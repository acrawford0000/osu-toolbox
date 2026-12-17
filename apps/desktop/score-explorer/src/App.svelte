<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import { playback } from '@osu-toolbox/ui';
  import { library, music } from '@osu-toolbox/score-bridge';
  import Program from '@osu-toolbox/module-score-explorer';
  playback.configure(music);
</script>

<UpdateHost>
  <Program {library} />
</UpdateHost>
