<script lang="ts">
  import { Button, Checkbox, Dialog, Field, Layout, Note, LabelValue } from '@osu-toolbox/ui';
  import { allowsLayer, visible, names, type Book, type Screen, type Box } from './studio';
  let {
    screen,
    group,
    size,
    book,
    createScene,
    deleteScene,
    showLayer,
    boxes,
    active,
  }: {
    screen: Screen;
    group: string;
    size: string;
    book: Book;
    createScene: (name: string, duplicate: boolean) => void;
    deleteScene: () => void;
    showLayer: (key: string, value: boolean) => void;
    boxes: Record<string, Box>;
    active: boolean;
  } = $props();
  let name = $state('');
  let clean = $derived(name.trim());
  let custom = $derived(screen.id.startsWith('custom-'));
  let error = $derived(
    clean.length > 40
      ? 'Choose a name up to 40 characters.'
      : book.screens.some((s) => s.name.toLowerCase() === clean.toLowerCase())
        ? 'That scene name is taken.'
        : undefined,
  );
  function add(copy: boolean) {
    createScene(clean, copy);
    name = '';
  }
</script>

<LabelValue>
  {screen.name} · {screen.kind === 'Title' ? 'Title screen' : screen.kind + ' layout'}
</LabelValue>
<Field label="Scene name" placeholder="e.g. Technical break" bind:value={name} {error} clearable />
<Layout kind="row">
  <Button size="sm" disabled={!clean || !!error} onclick={() => add(false)}>New scene</Button>
  <Button size="sm" variant="outline" disabled={!clean || !!error} onclick={() => add(true)}>
    Duplicate scene
  </Button>
  {#if custom}
    <Button
      size="sm"
      variant="outline"
      disabled={!clean || !!error}
      onclick={() => {
        screen.name = clean;
        name = '';
      }}
    >
      Rename
    </Button>
  {/if}
</Layout>
<Note>
  New scenes start with a title. Duplicate keeps this layout across team sizes. Live chat always
  starts off.
</Note>
{#if allowsLayer(screen.kind, 'headline') && visible(boxes, 'headline')}
  <Field
    label="Headline"
    bind:value={() => screen.headline, (v) => (screen.headline = v.slice(0, 180))}
  />
  <Field
    label="Subtitle"
    placeholder="Defaults to the round"
    bind:value={() => screen.subtitle, (v) => (screen.subtitle = v.slice(0, 180))}
    clearable
  />
{/if}
<LabelValue>
  Preview layers · {group} · {size === 'custom' ? 'Custom' : size + 'v' + size}
</LabelValue>
<Layout kind="duo">
  {#each ['chat', 'headline', 'header', 'result', 'song', 'lead', 'rosters', 'pool', 'players'].filter( (k) => allowsLayer(screen.kind, k) ) as key (key)}
    <Checkbox
      label={names[key]!}
      bind:checked={() => visible(boxes, key), (v) => showLayer(key, v)}
    />
  {/each}
</Layout>
{#if screen.kind === 'Post-game'}
  <Note>Only the confirmed map result and team banner are available here.</Note>
{:else}
  <Note>
    Move or resize these layers in Edit layout. Use Song &amp; chat for manual messages and Scores
    for live chat.
  </Note>
{/if}
{#if custom}
  <Dialog
    trigger="Delete scene"
    title={'Delete ' + screen.name + '?'}
    description="Removes the scene from every team size and group in this preview."
    disabled={active}
    destructive
    confirm="Delete"
    onconfirm={deleteScene}
  />
  {#if active}<Note>Show another scene before deleting this one.</Note>{/if}
{/if}
