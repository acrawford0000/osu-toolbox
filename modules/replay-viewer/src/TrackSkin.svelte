<script lang="ts">
  import SkinPicker from './SkinPicker.svelte';
  import { Layout, LabelValue } from '@osu-toolbox/ui';
  import type { Session, Track } from './session.svelte';
  let {
    session: s,
    track: t,
    grid = false,
  }: { session: Session; track: Track; grid?: boolean } = $props();
  const choices = $derived(
    t.id === 'A' ? s.links.choices.filter((x) => x.value !== 'main') : s.links.choices,
  );
</script>

<Layout kind="line">
  <LabelValue size="small">{t.id}</LabelValue>
  <SkinPicker
    search={s.skinSearch}
    compact
    label={'Skin for ' + t.id}
    searchLabel={'Search skins for ' + t.id}
    options={choices}
    disabled={s.p.skinBusy}
    bind:value={() => t.source, (source) => void s.choose(t, source, grid)}
  />
</Layout>
