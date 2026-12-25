<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import { playback } from '@osu-toolbox/ui';
  import { library, music, startScoreUpdates } from '@osu-toolbox/score-bridge';
  import { onMount } from 'svelte';
  import Program from '@osu-toolbox/module-score-explorer';
  onMount(startScoreUpdates);
  playback.configure(music);
</script>

<UpdateHost>
  <Program {library} />
</UpdateHost>
