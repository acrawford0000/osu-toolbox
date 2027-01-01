import type { DownloadEntry } from './desktop';

const labels: Record<DownloadEntry['phase'], string> = {
  waiting: 'Waiting',
  lookingUp: 'Looking up MD5',
  queued: 'Queued',
  downloading: 'Downloading',
  verifying: 'Checking exact revision',
  saved: 'Saved · Awaiting import',
  installed: 'Found locally',
  failed: 'Download failed',
  stopped: 'Stopped',
};

export function retryable(entry?: DownloadEntry) {
  return entry?.phase === 'stopped' || entry?.phase === 'failed';
}

export function downloadLabel(row: DownloadEntry) {
  return labels[row.phase] + (row.set ? ' · Set ' + row.set : '');
}
