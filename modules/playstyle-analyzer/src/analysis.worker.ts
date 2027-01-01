import {
  importedPlayerKey,
  applyTitleReadings,
  playerChoices,
  type Library,
  type PatternEntry,
} from '@osu-toolbox/score-queries';
import { analyze, type Scope } from './analysis';
let history: Library;
let tags: PatternEntry[] = [];
self.onmessage = ({
  data,
}: {
  data: { snapshot?: ArrayBuffer; tags?: PatternEntry[]; scope: Scope; id: number };
}) => {
  try {
    if (data.snapshot) {
      const decoded = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(data.snapshot));
      history = decoded.library ?? decoded;
      applyTitleReadings(history);
    }
    if (data.tags) tags = data.tags;
    const players = playerChoices(history.scores, history.playerAccounts);
    const scope = { ...data.scope };
    if (!players.some((p) => p.value === scope.player)) {
      const match = players.filter((p) => p.names.includes(history.defaultPlayer ?? ''));
      scope.player = (match.length === 1 ? match[0] : players[0])?.value ?? '';
      scope.mode = String(
        history.scores.find((s) => importedPlayerKey(s) === scope.player)?.mode ?? 0,
      );
    }
    self.postMessage({ id: data.id, scope, players, report: analyze(history.scores, tags, scope) });
  } catch {
    self.postMessage({ id: data.id, error: true });
  }
};
