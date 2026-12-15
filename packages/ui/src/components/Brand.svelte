<script lang="ts">
  import mark from '../mark.svg';
  let { name = 'Toolbox' }: { name?: string } = $props();
</script>

<div class="flex items-center gap-2.5 text-lg font-semibold tracking-tight">
  <img src={mark} width="34" height="34" alt="" />
  <span>osu! {name}</span>
</div>
