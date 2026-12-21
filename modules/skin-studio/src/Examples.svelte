<script lang="ts">
  import { Layout, Panel, Button, Note } from '@osu-toolbox/ui';
  import type { Studio } from './studio.svelte';
  import { hudCatalog } from './catalog';
  import { addLayer, changeLayer, layers } from './layout';
  let { s }: { s: Studio } = $props();
  const guides = [
    {
      title: 'Taiko recording overlay',
      description:
        'Stack live input and tempo in a single corner. Pick a taiko preview first to see the drum keys.',
      items: [
        [
          'PlayerName',
          'Replay player',
          'Bind the displayed name to the player being watched. A fixed text label would keep the same name on every recording.',
        ],
        [
          'PlayerFlag',
          'Country flag',
          'Place the player flag beside the name in lazer. Offline replays may lack country data.',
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
  let index = $state(0),
    step = $state(0);
  let guide = $derived(guides[index]!);
  let item = $derived(guide.items[step]!);
  let entry = $derived(hudCatalog.find((row) => row.id === item[0]));
  function add() {
    if (!s.draft || !entry) return;
    const scene = index === 1 ? 'song-select' : 'hud';
    const next = addLayer(s.draft.files, s.mode, entry.id, entry.type, undefined, { scene });
    const layer = layers(next, s.mode, scene)
      .filter((l) => l.scope === 'global')
      .at(-1)!;
    const x = index === 0 ? -32 : 42;
    const anchor = index === 0 ? 'TopRight' : 'TopLeft';
    s.edit(
      changeLayer(next, s.mode, layer.id, { anchor, origin: anchor, x, y: 64 + step * 62 }, scene),
    );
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
        index = i;
        step = 0;
      }}
    >
      {example.title}
    </Button>
  {/each}
</Layout>
<Layout kind="duo">
  <Panel title={guide.title} icon="Layers">
    <Note>{guide.description}</Note>
    {#each guide.items as row, i (row[0])}
      <Button
        variant={i === step ? 'secondary' : 'outline'}
        aria-pressed={i === step}
        onclick={() => (step = i)}
      >
        {i + 1} · {row[1]}
      </Button>
    {/each}
  </Panel>
  <Panel title={item[1]} icon="Info">
    <strong>{item[0]}</strong><Note>{item[2]}</Note>
    {#if entry?.addable && index !== 2 && s.draft?.client === 'lazer'}<Button
        disabled={s.busy}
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
