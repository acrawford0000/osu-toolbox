import type { Search } from './model';

export class ReplayFilters {
  revision: string | number | undefined;
  query = $state('');
  source = $state('');
  origin = $state('');
  mode = $state('');
  pages = $state([0]);
  refresh = $state(0);

  update(key: 'query' | 'source' | 'mode' | 'origin', value: string) {
    this[key] = value;
    this.pages = [0];
  }
  request(hash?: string, mode?: number): Search {
    return {
      query: this.query.trim(),
      kind: this.source || null,
      origin: this.origin || null,
      mode: mode ?? (this.mode ? Number(this.mode) : null),
      offset: this.pages.at(-1) ?? 0,
      hash: hash ?? null,
    };
  }
}
