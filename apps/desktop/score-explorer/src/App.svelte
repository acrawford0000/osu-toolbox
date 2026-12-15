<script lang="ts">
  import { AppShell } from '@osu-toolbox/ui';
  import { library } from '@osu-toolbox/score-bridge';
  import Program from '@osu-toolbox/module-score-explorer';
</script>

<AppShell name="Score Explorer">
  <Program {library} />
</AppShell>
