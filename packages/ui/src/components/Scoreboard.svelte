<script lang="ts">
  type Board = {
    teams: { id: number; name: string; points: number; total: string }[];
    phase: string;
    next: string;
    best: string;
    target: number;
    detail: string;
    layout: string;
  };
  let { board, large = false }: { board: Board; large?: boolean } = $props();
  const strip = $derived(board.layout === 'Score strip');
  const stacked = $derived(board.layout === 'Stacked');
</script>

{#snippet content()}
  <section
    aria-label="Scoreboard"
    class={[
      'grid w-full min-w-0 bg-card text-card-foreground tabular-nums wrap-anywhere',
      large ? 'p-4 sm:p-8 gap-5' : 'gap-3 rounded-xl border p-4',
    ]}
  >
    <div
      class={[
        'flex flex-wrap justify-center gap-x-3 gap-y-1 text-center font-medium',
        large ? 'text-lg sm:text-2xl' : 'text-sm',
      ]}
    >
      <strong class="text-primary">{board.phase}</strong>
      <span>{board.next}</span>
      <span class="text-muted-foreground">Best of {board.best} · First to {board.target}</span>
    </div>
    <div class={['grid gap-3', !stacked && 'grid-cols-2']}>
      {#each board.teams as team (team.id)}
        <div
          class={[
            'grid min-w-0 gap-2 border-t-4 pt-2',
            team.id === 0 ? 'border-chart-1' : 'border-chart-2',
            stacked ? 'grid-cols-[1fr_auto] items-center' : 'text-center',
          ]}
        >
          <div class={['font-semibold self-center', large ? 'text-xl sm:text-4xl' : 'text-base']}>
            {team.name}
          </div>
          <div
            class={[
              'font-bold leading-none',
              large ? (strip ? 'text-4xl sm:text-6xl' : 'text-6xl sm:text-8xl') : 'text-4xl',
            ]}
          >
            {team.points}
          </div>
          {#if !strip}
            <div
              aria-hidden="true"
              class={['flex gap-1', stacked ? 'col-span-2' : 'justify-center']}
            >
              {#each Array(board.target) as _, j (j)}
                <span
                  class={[
                    'h-2 flex-1 rounded-sm',
                    j >= team.points ? 'bg-secondary' : team.id === 0 ? 'bg-chart-1' : 'bg-chart-2',
                  ]}
                ></span>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </div>
    {#if !strip && board.detail}
      <div
        class={[
          'grid gap-1 text-center text-muted-foreground',
          large ? 'text-lg sm:text-2xl' : 'text-sm',
        ]}
      >
        <div>{board.detail}</div>
        <div class="grid grid-cols-2 gap-2">
          {#each board.teams as team (team.id)}<span>
              {stacked ? team.name + ' · ' : ''}{team.total}
            </span>{/each}
        </div>
      </div>
    {/if}
  </section>
{/snippet}
{#if large}
  <div
    class={['grid min-h-dvh bg-background text-foreground', strip ? 'items-start' : 'items-center']}
  >
    {@render content()}
  </div>
{:else}
  {@render content()}
{/if}
