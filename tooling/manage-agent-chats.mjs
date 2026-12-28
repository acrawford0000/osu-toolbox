// Codex agent helper. Pass the Codex app tools and an explicit project scope.
// Preview first. Never pass a chat's text as code or use titles alone for ownership.
export default async function manageAgentChats(
  tools,
  { prefix, workRoot, keep = [], action = 'preview', ids = [] },
) {
  if (!prefix?.trim() || !workRoot?.trim() || !['preview', 'archive', 'restore'].includes(action))
    throw Error('Supply the project title prefix and the unique worker directory.');
  const normalize = (value) => value.replaceAll('\\', '/').replace(/\/+$/, '');
  const root = normalize(workRoot);
  if (!/^(?:[A-Za-z]:)?\/[^/]+\/[^/]+\/[^/]+/.test(root) || root.includes('/../'))
    throw Error('Use a specific absolute project work directory.');
  const owned = (t) =>
    t.title?.startsWith(prefix) &&
    (normalize(t.summary ?? '').includes(root + '/') ||
      normalize(t.cwd ?? '').startsWith(root + '/'));
  async function inventory(archived) {
    let cursor;
    const seen = new Set();
    const rows = new Map();
    do {
      const reply = await tools.mcp__codex_app__list_threads({
        mode: 'history',
        source: 'codex',
        limit: 50,
        archived,
        cursor,
      });
      if (reply.isError) throw Error('Chat inventory failed.');
      const page = JSON.parse(reply.content[0].text);
      for (const t of page.threads) {
        if (owned(t)) rows.set(t.id, { id: t.id, title: t.title, status: t.status });
      }
      cursor = page.nextCursor;
      if (cursor && seen.has(cursor)) throw Error('Repeated page cursor.');
      seen.add(cursor);
    } while (cursor);
    return rows;
  }
  const restore = action === 'restore';
  const rows = await inventory(restore);
  const eligible = (t) => !keep.includes(t.id) && ['idle', 'notLoaded'].includes(t.status);
  const matched = [...rows.values()];
  if (action === 'preview')
    return { candidates: matched.filter(eligible), protected: matched.filter((t) => !eligible(t)) };
  if (!Array.isArray(ids) || !ids.length || ids.some((id) => typeof id !== 'string'))
    throw Error('Pass explicit IDs from a reviewed preview or an archive receipt.');
  const queue = [...new Set(ids)];
  const skipped = [],
    failed = [],
    changed = [];
  async function worker() {
    while (queue.length) {
      const id = queue.shift();
      const t = rows.get(id);
      if (!t || !eligible(t)) {
        skipped.push(id);
        continue;
      }
      try {
        const result = await tools.mcp__codex_app__set_thread_archived({
          source: 'codex',
          threadId: id,
          archived: !restore,
        });
        if (result.isError) failed.push(id);
        else changed.push(t);
      } catch {
        failed.push(id);
      }
    }
  }
  await Promise.all([worker(), worker(), worker()]);
  const after = await inventory(!restore);
  return {
    action,
    changed: changed.filter((t) => after.has(t.id)),
    unverified: changed.filter((t) => !after.has(t.id)),
    skipped,
    failed,
  };
}
