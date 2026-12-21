<script lang="ts">
  import { Button, Field, Layout, Modal } from '@osu-toolbox/ui';
  let { open = $bindable(false), load }: { open: boolean; load: (url: string) => void } = $props();
  let link = $state('');
  function submit() {
    load(link.trim());
    link = '';
    open = false;
  }
</script>

<Modal
  bind:open
  title="Open score link"
  description="Use your shared osu! connection to request a replay. Availability depends on the score."
>
  <Layout kind="inset">
    <Field label="osu! score URL" placeholder="https://osu.ppy.sh/scores/…" bind:value={link} />
    <Layout kind="actions">
      <Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
      <Button disabled={!link.trim()} onclick={submit}>Load replay</Button>
    </Layout>
  </Layout>
</Modal>
