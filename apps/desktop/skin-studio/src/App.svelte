<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '@osu-toolbox/module-skin-studio';
  import { playback } from '@osu-toolbox/ui';
  import { studioViewer as viewer, studio, music } from '@osu-toolbox/score-bridge';
  playback.configure(music);
</script>

<UpdateHost><Program {viewer} {studio} /></UpdateHost>
