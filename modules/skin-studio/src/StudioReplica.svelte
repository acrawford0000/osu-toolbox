<script lang="ts">
  import Replica from '@osu-toolbox/module-replay-viewer/preview';
  import StageSurface from './StageSurface.svelte';
</script>

<Replica>
  {#snippet stage(props)}
    <StageSurface {...props} />
  {/snippet}
</Replica>
