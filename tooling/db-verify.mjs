import { parseArgs } from 'node:util';
import { execFileSync } from 'node:child_process';
import { cargo, example } from './engine-tools.mjs';
import { main } from './work-files.mjs';
const checks = [
  'combined_load_counts_a_duplicate_once_and_keeps_raw_records',
  'local_replay_rejects_mismatched_combo_and_judgements',
  'attempts_resolve_verified_lazer_revisions_and_cached_aliases',
  'exports_both_clients_preserves_extensions_and_handles_merged_missing_copies',
  'renamed_stable_database_is_a_one_time_read_only_grant',
];
export function checkedTests(output, names = checks) {
  for (const name of names)
    if (!output.split('\n').some((l) => l.trim().endsWith(name + ' ... ok')))
      throw Error('Missing successful test: ' + name);
}
if (main(import.meta.url)) {
  const { values: o } = parseArgs({
    options: {
      count: { type: 'string', default: '200' },
      help: { type: 'boolean' },
      plan: { type: 'boolean' },
    },
  });
  if (!/^[1-9]\d{0,4}$/.test(o.count) || Number(o.count) > 99997) throw Error('Invalid count');
  if (o.help || o.plan)
    console.log(
      'pnpm db:verify [--count 200] · temporary stable snapshots + offline stable/lazer checks\n' +
        checks.join('\n'),
    );
  else {
    execFileSync(example('verify_database'), [o.count], { stdio: 'inherit' });
    const out = cargo(
      'test',
      '--locked',
      '-p',
      'score-engine',
      '--lib',
      '--test',
      'profile',
      '--',
      ...checks,
    );
    checkedTests(out);
    console.log(
      checks.length +
        ' synthetic integrity checks passed · source isolation, duplicates, replay identity, alias fallback and export',
    );
  }
}
