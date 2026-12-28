import assert from 'node:assert/strict';
import test from 'node:test';
import manage from './manage-agent-chats.mjs';

test('preview, scoped archive, skip active and restore across pages', async () => {
  const scope = { prefix: 'Port • ', workRoot: 'C:/project/worker/dir', keep: ['keep'] };
  const rows = ['ok', 'keep', 'busy', 'foreign', 'other', 'race'].map((id) => ({
    id,
    status: id === 'busy' ? 'active' : 'idle',
    title: id === 'other' ? 'Other task' : 'Port • ' + id,
    cwd: scope.workRoot + (id === 'foreign' ? '2' : '') + '/job',
    archived: false,
  }));
  const changed = [];
  const tools = {
    async mcp__codex_app__list_threads({ archived, cursor = 0 }) {
      const data = rows.filter((t) => t.archived === archived);
      return {
        content: [
          {
            text: JSON.stringify({
              threads: data.slice(cursor, cursor + 2),
              nextCursor: cursor + 2 < data.length ? cursor + 2 : null,
            }),
          },
        ],
      };
    },
    async mcp__codex_app__set_thread_archived({ threadId, archived }) {
      changed.push(threadId);
      rows.find((t) => t.id === threadId).archived = archived;
      return {};
    },
  };
  const preview = await manage(tools, scope);
  assert.deepEqual(
    preview.candidates.map((t) => t.id),
    ['ok', 'race'],
  );
  assert.deepEqual(changed, []);
  rows.at(-1).status = 'active';
  const result = await manage(tools, { ...scope, action: 'archive', ids: rows.map((t) => t.id) });
  assert.deepEqual(changed, ['ok']);
  assert.equal(result.changed.length, 1);
  assert.equal(result.skipped.length, 5);
  await manage(tools, { ...scope, action: 'restore', ids: ['ok'] });
  assert.equal(rows[0].archived, false);
  await assert.rejects(manage(tools, { ...scope, action: 'archive' }), /explicit IDs/);
});
