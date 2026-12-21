<script lang="ts">
  import { Layout, LabelValue, SearchPicker } from '@osu-toolbox/ui';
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
  <SearchPicker
    compact
    label={'Skin for ' + t.id}
    searchLabel={'Search skins for ' + t.id}
    placeholder="Skin, author or client…"
    options={choices}
    disabled={s.p.skinBusy}
    bind:value={() => t.source, (source) => void s.choose(t, source, grid)}
  />
</Layout>
