<script lang="ts">
  import { saveStoryboard } from '@osu-toolbox/score-bridge/storyboard';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-lyric-storyboard';
</script>

<UpdateHost><Program {saveStoryboard} /></UpdateHost>
