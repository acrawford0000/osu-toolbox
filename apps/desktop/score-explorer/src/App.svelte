<script lang="ts">
  import { AppShell } from '@osu-toolbox/ui';
  import { library } from '@osu-toolbox/score-bridge';
  import Program from '@osu-toolbox/module-score-explorer';
</script>

<Program {library}>
  {#snippet shell(rail, footer, body)}
    <AppShell name="Score Explorer" {rail} {footer}>{@render body()}</AppShell>
  {/snippet}
</Program>
