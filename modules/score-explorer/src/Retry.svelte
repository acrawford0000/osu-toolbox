<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { tick } from 'svelte';
  import {
    Badge,
    Button,
    Icon,
    Layout,
    LabelValue as Text,
    MediaRow,
    Pager,
    SplitCollection,
    StateView,
  } from '@osu-toolbox/ui';
  import { gainLabel, non300, scoreMods, type Score } from '@osu-toolbox/score-queries';
  import { resultSizes, type Workspace } from './workspace.svelte';
  import { acc, combo, day, pp } from './play';
  import RetryHelp from './RetryHelp.svelte';

  let { view }: { view: Workspace } = $props();
  let report = $derived(view.retry);
  let targets = $derived(
    view.activePins
      .map(({ pin, scope }, i) => {
        const item = report?.pins[i];
        const status = item?.key === pin.key ? item : undefined;
        return { pin, scope, score: status?.target, completion: status?.completion };
      })
      .reverse(),
  );
  let finished = $derived(targets.filter(({ pin, completion }) => pin.done || completion).length);
  let ss = $derived(view.retryGoal === 'ss');
  const goals = ['ss', 'pp'] as const;
  const ids = $props.id();

  async function pinPlay(score: Score, index: number) {
    const keyboard = document.activeElement?.id === ids + '-pin-' + index;
    await view.pinSuggestion(score);
    await tick();
    if (keyboard && document.activeElement === document.body) {
      const next = Math.min(index, (report?.suggestions.length ?? 0) - 1);
      (
        document.getElementById(ids + '-pin-' + next) ??
        document.getElementById(ids + '-goal-' + view.retryGoal)
      )?.focus({ preventScroll: true });
    }
  }
</script>

<SplitCollection
  label="Recommendations"
  sideLabel="Pinned plays"
  resetKey={JSON.stringify([
    view.filters.player,
    view.filters.mode,
    view.retryGoal,
    view.filters.collection,
    view.page,
    view.retrySize,
  ])}
>
  {#snippet heading()}
    <Layout kind="line">
      <Text tone="accent"><Icon name="ListRestart" size={18} /></Text>
      <Text size="large">Recommendations</Text>
      <Badge variant="secondary">{report?.total ?? '…'}</Badge>
      <RetryHelp />
    </Layout>
    <Layout kind="row">
      <Text size="tiny" tone="muted">Goal</Text>
      <Layout kind="group">
        {#each goals as goal (goal)}
          <Button
            id={ids + '-goal-' + goal}
            size="sm"
            variant={goal === view.retryGoal ? 'default' : 'ghost'}
            aria-pressed={goal === view.retryGoal}
            onclick={() => view.changeGoal(goal)}
          >
            {goal.toUpperCase()}
          </Button>
        {/each}
      </Layout>
    </Layout>
  {/snippet}
  {#each report?.suggestions ?? [] as { score: s }, i (s.id)}
    {@const errors = non300(s)}
    {@const label = songTitle(s) + ' · ' + s.difficulty}
    <MediaRow
      src={view.artwork[s.id]}
      heading={songTitle(s)}
      tag={scoreMods(s)}
      byline={s.artist +
        ' · ' +
        s.difficulty +
        (s.stars !== null ? ' · ★ ' + s.stars.toFixed(2) : '')}
      open={{ label: 'Inspect ' + label, onclick: () => view.showDetails(s) }}
    >
      <Layout kind="line">
        <Text tone={s.misses ? 'negative' : 'positive'} size="tiny">
          {s.fc ? 'FC' : s.misses + ' ' + (s.misses === 1 ? 'miss' : 'misses')}
        </Text>
        <Text tone="muted" size="tiny">·</Text>
        <Text size="tiny">{ss ? pp(s.pp) + ' pp' : acc(s.accuracy)}</Text>
        <Text tone="muted" size="tiny">· {combo(s)}</Text>
      </Layout>
      {#snippet metrics()}
        <Layout kind="line">
          <Text size="large">{ss ? acc(s.accuracy) : pp(s.pp)}</Text>
          {#if !ss}<Text size="tiny" tone="muted">pp</Text>{/if}
        </Layout>
        <Text tone="muted"><Icon name="ArrowRight" size={16} /></Text>
        <Layout kind="tight">
          <Layout kind="line">
            <Text size="large">{ss ? '100%' : pp(s.fcPp)}</Text>
            <Text size="tiny" tone="muted">{ss ? 'SS' : 'pp if FC'}</Text>
          </Layout>
          <Text tone="positive" size="small">
            {ss
              ? errors + (s.mode === 0 ? ' non-300' : ' imperfect hit') + (errors === 1 ? '' : 's')
              : gainLabel(s) + ' pp'}
          </Text>
        </Layout>
      {/snippet}
      {#snippet actions()}
        <Button
          id={ids + '-pin-' + i}
          aria-label={'Pin ' + label}
          size="sm"
          variant="secondary"
          onclick={() => pinPlay(s, i)}
        >
          <Text tone="accent"><Icon name="Pin" size={14} /></Text>Pin
        </Button>
      {/snippet}
    </MediaRow>
  {:else}
    {#if !view.loading && !view.error}
      <StateView
        title={ss ? 'No SS retries yet' : 'No PP retries yet'}
        description={ss
          ? 'Look for plays with at least 99% accuracy that still have imperfect hits. Try another player or mode.'
          : 'No close plays with a projected full combo gain. Try SS, another player or a different mode.'}
      />
    {/if}
  {/each}
  {#snippet footer()}
    <Pager
      page={report?.page ?? 0}
      size={view.retrySize}
      pageSize={{ choices: resultSizes, change: (size) => view.changeResultSize(size) }}
      total={report?.total ?? 0}
      change={(p) => view.refresh(p)}
      noun="recommendations"
    />
  {/snippet}

  {#snippet sideHeading()}
    <Layout kind="line">
      <Text tone="accent"><Icon name="Pin" size={18} /></Text><Text size="large">Pinned plays</Text>
      <Badge variant="secondary">{targets.length}</Badge>
    </Layout>
    {#if targets.length}<Text size="tiny" tone="muted">
        {targets.length - finished} to retry · {finished} completed
      </Text>{/if}
  {/snippet}
  {#snippet side()}
    {#each targets as { pin, scope, score, completion } (scope + pin.key)}
      {@const done = pin.done || !!completion}
      {@const heading = songTitle(score ?? pin)}
      <MediaRow
        src={score && view.artwork[score.id]}
        {heading}
        tag={score && scoreMods(score)}
        byline={pin.difficulty + (score?.artist ? ' · ' + score.artist : '')}
      >
        <Layout kind="line">
          {#if score}<Text size="tiny"><strong>{pp(score.pp)} pp</strong></Text>{/if}
          <Text size="tiny" tone="muted">{score ? day(score) : pin.date.slice(0, 10)}</Text>
          {#if pin.goal}<Text size="tiny" tone="accent">{pin.goal.toUpperCase()}</Text>{/if}
        </Layout>
        {#if pin.note}<Text size="tiny">{pin.note}</Text>{/if}
        {#snippet actions()}
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={'Unpin ' + heading}
            onclick={() => view.updateList(scope, pin.key)}
          >
            <Icon name="PinOff" size={16} />
          </Button>
        {/snippet}
        {#snippet footer()}
          <Layout kind="line">
            <Text tone={done ? 'positive' : 'muted'} size="tiny">
              <Icon name={done ? 'CircleCheck' : 'CircleDashed'} size={14} />
            </Text>
            <Text tone={done ? 'positive' : 'muted'} size="tiny">
              {done ? 'Completed' : score ? 'To retry' : 'Play unavailable'}
            </Text>
          </Layout>
          <Layout kind="line">
            <Button
              variant="outline"
              size="sm"
              disabled={!score}
              onclick={() => {
                if (score) view.showDetails(score);
              }}
            >
              Open play
            </Button>
            {#if completion}
              <Button variant="secondary" size="sm" onclick={() => view.showDetails(completion)}>
                View result
              </Button>
            {:else}
              <Button
                variant="secondary"
                size="sm"
                onclick={() => view.updateList(scope, pin.key, true)}
              >
                <Icon name={pin.done ? 'RotateCcw' : 'Check'} size={14} />{pin.done
                  ? 'Undo'
                  : 'Mark complete'}
              </Button>
            {/if}
          </Layout>
        {/snippet}
      </MediaRow>
    {:else}
      <StateView
        title="No pinned plays yet"
        description="Pin a recommendation or choose Pin for retry in play details."
      />
    {/each}
  {/snippet}
  {#snippet sideFooter()}
    <Layout kind="center">
      <Text tone="muted"><Icon name={ss ? 'Star' : 'Calculator'} size={14} /></Text>
      <Text tone="muted" size="tiny">
        {ss ? 'SS requires a perfect play.' : 'PP if FC is an estimate for a full combo.'}
      </Text>
    </Layout>
  {/snippet}
</SplitCollection>
