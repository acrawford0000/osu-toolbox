import type { Report } from './desktop';

type FileInfo = Report['files'][number];
export const pageSize = 25;
export function resourceFilters() {
  return { query: '', kind: '', status: '', source: '', page: 0, selected: -1, issuePage: 0 };
}

function category(file: FileInfo) {
  // Prefer detected media over an extension that may be incorrect.
  const format = file.detail?.split(' · ', 1)[0];
  if (format === 'MP4') return 'Video';
  if (format === 'Background' || format === 'Sprite') return 'Image';
  if (format && ['WAV', 'Ogg Vorbis', 'FLAC', 'MP3', 'Audio'].includes(format)) return 'Audio';
  if (/\.(mp3|ogg|wav|flac|opus|m4a)$/i.test(file.name)) return 'Audio';
  if (/\.(jpg|jpeg|png|bmp|gif|webp)$/i.test(file.name)) return 'Image';
  if (/\.(mp4|m4v|avi|flv|mov|wmv|mkv|webm|mpg|mpeg)$/i.test(file.name)) return 'Video';
  return 'Other';
}

export function inventory(report: Report) {
  const links = new Map<string, number[]>();
  for (const [index, issue] of report.issues.entries()) {
    const file = issue.file ?? (issue.map === null ? undefined : report.maps[issue.map]?.file);
    if (!file) continue;
    const indices = links.get(file) ?? [];
    indices.push(index);
    links.set(file, indices);
  }
  return report.files.map((file, index) => ({
    index,
    file,
    kind: category(file),
    issues: links.get(file.name) ?? [],
  }));
}

export function matchFiles(
  rows: ReturnType<typeof inventory>,
  filters: ReturnType<typeof resourceFilters>,
) {
  const { query, kind, status, source } = filters;
  const term = query.trim().toLowerCase();
  return rows.filter(
    (row) =>
      (!kind || row.kind === kind) &&
      (!source ||
        (source === 'shared'
          ? row.file.references?.shared
          : row.file.references?.maps.includes(Number(source)))) &&
      (!status ||
        (status === 'findings'
          ? row.issues.length > 0
          : status === 'metadata'
            ? !row.file.available
            : !!row.file.detail)) &&
      (!term ||
        row.file.name.toLowerCase().includes(term) ||
        row.file.detail?.toLowerCase().includes(term)),
  );
}

export function mediaFacts(file: FileInfo) {
  const parts = file.detail?.split(' · ');
  if (!parts) return [];
  const [format, property, rate, audio] = parts;
  const dimensions = property?.match(/^(\d+) × (\d+)$/);
  if (dimensions) {
    const w = Number(dimensions[1]),
      h = Number(dimensions[2]);
    let a = w,
      b = h;
    while (b) [a, b] = [b, a % b];
    return [
      [format === 'MP4' ? 'Container' : 'Role', format],
      ['Dimensions', property + ' px'],
      ...(w && h
        ? [
            ['Aspect ratio', w / a + ':' + h / a],
            ['Pixels', (w * h).toLocaleString()],
          ]
        : []),
      ...(rate ? [['Sound', rate]] : []),
    ];
  }
  if (format && property && rate && audio) {
    return [
      ['Codec', format],
      ['Duration', property],
      ['Bitrate', rate],
      ['Sample rate and channels', audio],
    ];
  }
  return [['Inspection', file.detail]];
}

export function spectrumFacts(spectrum: NonNullable<FileInfo['spectrum']>): [string, string][] {
  if (spectrum.status !== 'measured') {
    const reason = {
      limited: 'Analysis limit reached',
      tooShort: 'Too few frames for one window',
      unavailable: 'Could not measure this excerpt',
    };
    return [['Opening spectrum', reason[spectrum.status]]];
  }
  const { frames, rate, window, peak, bands } = spectrum;
  return [
    [
      'Opening spectrum',
      ((1000 * frames) / rate).toFixed(1) + ' ms · ' + frames / window + ' × ' + window + ' frames',
    ],
    ['FFT bin spacing', (rate / window).toFixed(2) + ' Hz'],
    ['Strongest frequency bin', peak === null ? 'No non-DC power' : peak.toFixed(1) + ' Hz'],
    ...bands.map(([low, high, percent]): [string, string] => [
      low + '–' + high + ' Hz',
      percent > 0 && percent < 0.1 ? '<0.1%' : percent.toFixed(1) + '%',
    ]),
  ];
}
