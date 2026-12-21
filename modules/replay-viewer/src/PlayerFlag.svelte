<script lang="ts">
  import { Button, Field, Icon, Layout, Note, Select } from '@osu-toolbox/ui';
  import { countryName, countryOptions, flagTarget, identity, saved, updateFlag } from './flags';
  import type { FlagAction, FlagTarget, Replay, Viewer } from './model';
  import { message } from './player.svelte';

  let {
    viewer,
    replay,
    second = null,
    secondId = 'B',
  }: { viewer: Viewer; replay: Replay; second?: Replay | null; secondId?: string } = $props();
  let side = $state('a');
  const current = $derived(side === 'b' && second ? second : replay);
  const source = $derived(identity(current));
  const target = $derived(flagTarget(current));
  const account = $derived(
    typeof target === 'object' && 'account' in target ? target.account : null,
  );
  const unverified = $derived(typeof source === 'object' && 'recording' in source);
  const record = $derived(saved(target));
  let editingId = $derived(
    current.playerIdInferred && current.playerId ? String(current.playerId) : '',
  );
  const validId = $derived(
    /^[1-9]\d{0,9}$/.test(editingId) && Number(editingId) > 1 && Number(editingId) <= 2147483647,
  );
  let pending = $state(false);
  let feedback = $state.raw<{ replay: Replay; text: string }>();

  async function change(key: FlagTarget, action: FlagAction) {
    if (pending || !viewer.playerFlag) return;
    pending = true;
    const player = current;
    feedback = undefined;
    try {
      await updateFlag(viewer, key, action);
      const text =
        action === 'refresh'
          ? 'Profile updated. ' +
            (saved(key)?.manual
              ? 'Choose Automatic to use the saved country.'
              : 'The flag is available offline.')
          : 'Saved on this device.';
      feedback = { replay: player, text };
    } catch (error) {
      feedback = { replay: player, text: message(error) };
    } finally {
      pending = false;
    }
  }
</script>

<Layout kind="compact">
  <Layout kind="between">
    <Layout kind="line"><Icon name="UserRound" /><strong>Player flag</strong></Layout>
    {#if second}
      <Select
        compact
        label="Flag player"
        options={[
          { label: 'A · ' + replay.player, value: 'a' },
          { label: secondId + ' · ' + second.player, value: 'b' },
        ]}
        bind:value={side}
        disabled={pending}
      />
    {/if}
  </Layout>
  <Note>
    {current.player || 'Unknown player'} · {account
      ? 'osu! account #' + account
      : current.auto
        ? 'Auto previews only'
        : 'This recording only'}
  </Note>
  {#if unverified && !account}
    <Layout kind="field-action">
      <Field
        label="osu! account ID (optional)"
        placeholder="Numeric profile ID"
        bind:value={editingId}
        disabled={pending}
      />
      <Button
        variant="outline"
        disabled={pending || !validId || !viewer.playerFlag}
        onclick={() => change(source, { link: Number(editingId) })}
      >
        Use account
      </Button>
    </Layout>
    <Note>
      {current.playerIdInferred
        ? 'This ID comes from an older import. Confirm it only if it belongs to this player.'
        : 'This replay has no confirmed account. You can choose a country without linking one.'} This
      only affects flags.
    </Note>
  {/if}
  <Layout kind="field-action">
    <Select
      label="Flag country"
      options={[
        {
          label: record?.cached
            ? 'Automatic · ' + countryName(record.cached)
            : 'Automatic · No saved country',
          value: '',
        },
        { label: 'Hidden', value: 'hidden' },
        ...countryOptions,
      ]}
      disabled={pending || !viewer.playerFlag}
      bind:value={() => record?.manual ?? '', (value) => change(target, { set: value || null })}
    />
    {#if account}
      <Button
        variant="outline"
        disabled={pending || !viewer.playerFlag}
        onclick={() => change(target, 'refresh')}
      >
        <Icon name="RefreshCw" />{pending
          ? 'Saving…'
          : record?.cached
            ? 'Refresh from osu!'
            : 'Get flag from osu!'}
      </Button>
    {/if}
  </Layout>
  {#if account && unverified}
    <Button
      size="sm"
      variant="ghost"
      disabled={pending}
      onclick={() => change(source, { link: null })}
    >
      Unlink this recording
    </Button>
  {/if}
  <Note>
    Shown on lazer skins with a Player Flag layer. {account
      ? 'Lookup uses the public profile ID. Manual choices stay in effect until you select Automatic.'
      : 'The saved choice stays local and does not change the exported skin.'}
  </Note>
  {#if feedback?.replay === current}<Note live>{feedback.text}</Note>{/if}
</Layout>
