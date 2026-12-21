<script lang="ts">
  import { Layout, Panel, Button, Note, PreviewFrame } from '@osu-toolbox/ui';
  import { observeSurface } from '@osu-toolbox/module-replay-viewer/studio';
  import { drawExample, exampleStepAt } from './example-preview';
  import { defaultMark } from './preview';
  import type { Studio } from './studio.svelte';
  import { hudCatalog } from './catalog';
  import { addLayer, changeLayer, layers } from './layout';
  let { s }: { s: Studio } = $props();
  const guides = [
    {
      title: 'Taiko recording overlay',
      description:
        'Stack live inputs and tempo in a recording overlay. Adding an element here selects your taiko preview and edits only its taiko layer.',
      items: [
        [
          'PlayerName',
          'Replay player',
          'Bind the displayed name to the player being watched. A fixed text label would keep the same name on every recording.',
        ],
        [
          'PlayerFlag',
          'Country flag',
          'Place the flag beside the player name. Open Player flag in the workspace to look up the account or choose a country for this preview. The exported layer follows the player in lazer.',
        ],
        [
          'DefaultKeyCounterDisplay',
          'Drum inputs',
          'Show key activity below the username. Adjust scale before setting spacing.',
        ],
        [
          'ClicksPerSecondCounter',
          'Keys per second',
          'Show bursts of consecutive hits directly below the key counter.',
        ],
        ['BPMCounter', 'Tempo', 'Keep tempo and input speed together so viewers can compare them.'],
      ],
    },
    {
      title: 'Song select reading list',
      description:
        'Keep the song wheel unobstructed and put key attributes in one vertical column.',
      items: [
        [
          'BeatmapAttributeText',
          'Difficulty',
          'Choose the attribute in its properties and use the same anchor for every row.',
        ],
        [
          'BoxElement',
          'Contrast',
          'Place a subtle box behind the column for bright backgrounds. Move it below the labels in the layer list.',
        ],
        ['TextElement', 'Caption', 'Use a short heading and match the weight of nearby labels.'],
      ],
    },
    {
      title: 'Personal artwork',
      description: 'Use your own transparent art as a corner mascot in a lazer skin.',
      items: [
        [
          'SkinnableSprite',
          'Image',
          'Drop a PNG while editing, confirm adding it to the scene, and choose the bottom right anchor and origin. Nudge it inward and check both wide and narrow ratios.',
        ],
      ],
    },
  ] as const;
  let index = $derived(s.example.index);
  let step = $derived(s.example.step);
  let canvas = $state<HTMLCanvasElement>();
  let version = $state(0);
  $effect(() => {
    if (canvas) return observeSurface([canvas], 1, () => version++);
  });
  $effect(() => {
    if (canvas && version) drawExample(canvas, index, step);
  });
  function select(x: number, y: number) {
    const hit = exampleStepAt(x, y, index);
    if (hit !== undefined) s.example.step = hit;
  }
  let guide = $derived(guides[index]!);
  let item = $derived(guide.items[step]!);
  let entry = $derived(hudCatalog.find((row) => row.id === item[0]));
  async function add() {
    if (!s.draft || s.draft.client !== 'lazer' || !entry?.addable || index === 2) return;
    const taiko = index === 0,
      selected = entry,
      position = step;
    const scene = taiko ? 'hud' : 'song-select';
    const scope = taiko ? 'taiko' : 'global';
    if (taiko && s.mode !== 1) {
      await s.preview(s.bookmarks[1] ?? { ...defaultMark(1), ratio: s.ratio });
      if (s.p.problem || s.mode !== 1)
        throw Error('Choose a taiko preview before adding this element.');
    }
    const next = addLayer(s.draft.files, s.mode, selected.id, selected.type, undefined, {
      scene,
      scope,
    });
    const layer = layers(next, s.mode, scene)
      .filter((l) => l.scope === scope && !l.parentId)
      .at(-1)!;
    const anchor = taiko ? 'TopRight' : 'Centre';
    const placement = taiko
      ? { x: position === 0 ? -80 : -26, y: [94, 94, 150, 218, 264][position]! }
      : position === 1
        ? { x: 16, y: 28, width: 196, height: 286, color: '#0b1424', opacity: 0.8 }
        : position === 2
          ? { x: 16, y: -76, text: 'MAP STATS' }
          : { x: 16, y: -16 };
    s.edit(changeLayer(next, s.mode, layer.id, { anchor, origin: anchor, ...placement }, scene));
    s.scene = scene;
    s.layerId = layer.id;
    s.view = 'edit';
    s.page = 'workspace';
  }
</script>

<Layout kind="row">
  {#each guides as example, i (example.title)}
    <Button
      variant={i === index ? 'secondary' : 'outline'}
      aria-pressed={i === index}
      onclick={() => {
        s.example = { index: i, step: 0 };
      }}
    >
      {example.title}
    </Button>
  {/each}
</Layout>
<Layout kind="inspector">
  <Panel title={guide.title} icon="Layers">
    <PreviewFrame
      label={guide.title + ' · annotated example'}
      ratio={16 / 9}
      bind:canvas
      hit={select}
    />
    <Note>Illustrative preview · Select a numbered marker or an element below.</Note>
    <Layout kind="row">
      {#each guide.items as row, i (row[0])}
        <Button
          variant={i === step ? 'secondary' : 'outline'}
          aria-pressed={i === step}
          onclick={() => (s.example.step = i)}
        >
          {i + 1} · {row[1]}
        </Button>
      {/each}
    </Layout>
  </Panel>
  <Panel title={item[1]} icon="Info">
    <Note>{guide.description}</Note>
    <strong>{item[0]}</strong><Note>{item[2]}</Note>
    {#if entry?.addable && index !== 2 && s.draft?.client === 'lazer'}<Button
        disabled={s.busy || !!s.layoutReview}
        onclick={() => s.run(add)}
      >
        Add to {s.draft.name}
      </Button>
    {:else if s.draft?.client !== 'lazer'}<Button
        variant="outline"
        onclick={() => (s.page = 'library')}
      >
        Choose a lazer skin
      </Button>
    {:else if index === 2}<Button
        onclick={() => {
          s.page = 'workspace';
          s.scene = 'hud';
        }}
      >
        Open workspace
      </Button>
    {:else}<Note>Reference only. Configure this component in lazer.</Note>{/if}
  </Panel>
</Layout>
