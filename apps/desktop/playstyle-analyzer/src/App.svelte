<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import { playstyle } from '@osu-toolbox/score-bridge';
  import Program from '@osu-toolbox/module-playstyle-analyzer';
</script>

<UpdateHost><Program desktop={playstyle} /></UpdateHost>
