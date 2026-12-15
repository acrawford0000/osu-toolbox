<script lang="ts">
  import { Badge, Dialog, Layout, Note, Table } from '@osu-toolbox/ui';
  import { judgments, modes, mods, percent, points, utc, type Score } from './model';

  let { rows }: { rows: { score: Score; time: number }[] } = $props();
  const number = new Intl.NumberFormat('en-US');
</script>

<Table.Root aria-label="Matching scores">
  <Table.Header>
    <Table.Row>
      {#each ['Beatmap', 'Player', 'Mods', 'Accuracy', 'Combo', 'Result', 'PP', 'Played (UTC)', 'Play'] as heading (heading)}
        <Table.Head scope="col">{heading}</Table.Head>
      {/each}
    </Table.Row>
  </Table.Header>
  <Table.Body>
    {#each rows as { score: s, time } (s.id)}
      <Table.Row>
        <Table.Cell wrap>
          <strong>{s.title}</strong><Note>{s.artist} · {s.difficulty}</Note>
        </Table.Cell>
        <Table.Cell wrap>{s.player || 'Unknown'}<Note>{modes[s.mode]}</Note></Table.Cell>
        <Table.Cell wrap>{mods(s)}<Note>{s.sources.join(' + ')}</Note></Table.Cell>
        <Table.Cell numeric>{percent(s.accuracy)}</Table.Cell>
        <Table.Cell numeric>{s.combo}×</Table.Cell>
        <Table.Cell>
          {#if s.ss}<Badge variant="success">SS</Badge>
          {:else if s.fc}<Badge variant="success">FC</Badge>
          {:else if s.misses}<Badge variant="warning">{s.misses}× miss</Badge>
          {:else}<Badge variant="secondary">No miss</Badge>{/if}
        </Table.Cell>
        <Table.Cell numeric>{points(s.pp)}</Table.Cell>
        <Table.Cell numeric>{utc(time).slice(0, 10)}<Note>{utc(time).slice(11)}</Note></Table.Cell>
        <Table.Cell>
          <Dialog
            trigger="Details"
            triggerLabel={'Details for ' +
              s.title +
              ' by ' +
              s.player +
              ' at ' +
              utc(time) +
              ' UTC'}
            title={s.title}
            description={s.artist +
              ' · ' +
              s.difficulty +
              ' · mapped by ' +
              (s.mapper || 'Unknown')}
          >
            <Layout>
              <p>{s.player || 'Unknown'} · {modes[s.mode]} · {mods(s)} · {utc(time)} UTC</p>
              <Layout kind="row">
                {#each s.sources as client (client)}<Badge variant="secondary">
                    {client}
                  </Badge>{/each}
                <Badge>{s.gameplayLazer ? 'lazer' : 'stable'} scoring</Badge>
              </Layout>
              <p>
                {number.format(s.rawScore)} points · {percent(s.accuracy)} · {s.combo} / {s.maxCombo ??
                  '—'} combo
              </p>
              <Table.Root aria-label="Hit judgments">
                <Table.Header>
                  <Table.Row>
                    <Table.Head scope="col">Judgment</Table.Head><Table.Head scope="col">
                      Count
                    </Table.Head>
                  </Table.Row>
                </Table.Header>
                <Table.Body>
                  {#each judgments(s) as [label, count] (label)}
                    <Table.Row>
                      <Table.Cell>{label}</Table.Cell><Table.Cell numeric>
                        {number.format(count)}
                      </Table.Cell>
                    </Table.Row>
                  {/each}
                </Table.Body>
              </Table.Root>
              <Note>{points(s.stars)} stars · {points(s.pp)} PP · {points(s.fcPp)} PP if FC</Note>
              <Note>
                Saved {s.calculator === 'rosu' ? 'rosu-pp' : 'lazer'} metrics. A dash means unavailable.
              </Note>
            </Layout>
          </Dialog>
        </Table.Cell>
      </Table.Row>
    {/each}
  </Table.Body>
</Table.Root>
