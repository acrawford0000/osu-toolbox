// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import { ScoreStore, type ScoreMethod, type ScoreRequest, type ScoreReply } from './scoreStore.ts';

const library = new ScoreStore();
// TypeScript's private methods are still reachable by name at runtime.
const methods = {
  load: true,
  sample: true,
  closed: true,
  identity: true,
  setNameLinks: true,
  patch: true,
  setCollection: true,
  setPatterns: true,
  patternSummary: true,
  patternFor: true,
  scoreMap: true,
  mapMatches: true,
  mapAttempts: true,
  query: true,
  nearby: true,
  lookup: true,
  rank: true,
  attempts: true,
  compare: true,
  clearComparison: true,
  retry: true,
  export: true,
} satisfies Record<ScoreMethod, true>;

self.onmessage = ({ data }: MessageEvent<ScoreRequest>) => {
  const { id, method, args } = data;
  try {
    if (!Object.hasOwn(methods, method) || !Array.isArray(args)) {
      throw new Error('Unsupported score request.');
    }
    const value = Reflect.apply(library[method], library, args);
    self.postMessage({ id, value } satisfies ScoreReply);
  } catch (error) {
    self.postMessage({ id, error: String(error) } satisfies ScoreReply);
  }
};
