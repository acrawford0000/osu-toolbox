export const defaults = {
  version: 1,
  source: '',
  offset: '0',
  tail: '3000',
  style: 'fade',
  position: 'bottom',
  color: '#ffffff',
};
export type Project = typeof defaults;
export type Cue = { start: number; end: number; text: string; line: number };
export const sourceLimit = 128 * 1024;
const maxCues = 500;
export function readProject(input: string): Project {
  if (input.length > 1024 * 1024) throw Error('Project exceeds 1 MiB.');
  let p;
  try {
    p = JSON.parse(input);
  } catch {
    throw Error('Invalid project JSON.');
  }
  if (
    p?.version !== 1 ||
    typeof p.source !== 'string' ||
    p.source.length > sourceLimit ||
    !['fade', 'cut', 'bold'].includes(p.style) ||
    !['bottom', 'center', 'top'].includes(p.position) ||
    typeof p.color !== 'string' ||
    !/^#[a-f0-9]{6}$/i.test(p.color) ||
    [p.offset, p.tail].some((v) => typeof v !== 'string' || v.length > 32)
  )
    throw Error('Invalid or unsupported project.');
  const { version, source, offset, tail, style, position, color } = p;
  return { version, source, offset, tail, style, position, color };
}
function problem(line: number, reason: string): never {
  throw Error('Line ' + line + ' · ' + reason);
}
function integer(value: string, min: number, max: number, label: string) {
  if (
    value.length > 32 ||
    !/^[+-]?\d{1,9}$/.test(value.trim()) ||
    Number(value) < min ||
    Number(value) > max
  )
    throw Error(label + ' must be a whole number from ' + min + ' to ' + max + ' ms.');
  return Number(value);
}
function srt(lines: string[]) {
  const cues: Cue[] = [];
  let index = 0;
  const clock = (t: string) => {
    const [h, m, s, ms] = t.split(/[:,.]/).map(Number);
    return ((h! * 60 + m!) * 60 + s!) * 1000 + ms!;
  };
  while (index < lines.length) {
    if (!lines[index]!.trim()) {
      index++;
      continue;
    }
    if (/^\d+$/.test(lines[index]!.trim())) index++;
    const line = index + 1;
    const times = lines[index++]
      ?.trim()
      .match(/^(\d{2}:[0-5]\d:[0-5]\d[.,]\d{3})\s*-->\s*(\d{2}:[0-5]\d:[0-5]\d[.,]\d{3})$/);
    if (!times) problem(line, 'Expected HH:MM:SS,mmm --> HH:MM:SS,mmm.');
    const body = [];
    while (index < lines.length && lines[index]!.trim()) {
      if (lines[index]!.includes('-->')) problem(index + 1, 'Separate SRT cues with a blank line.');
      body.push(lines[index++]!.trim());
    }
    if (!body.length) problem(line, 'Add text after the time range.');
    cues.push({ start: clock(times[1]!), end: clock(times[2]!), text: body.join('\n'), line });
    if (cues.length > maxCues) problem(line, 'Use up to 500 cues.');
  }
  return cues;
}
function lrc(lines: string[], tail: number) {
  const stamps: Cue[] = [];
  let advance: number | undefined;
  lines.forEach((row, i) => {
    const line = i + 1;
    const str = row.trim();
    if (!str || /^\[(?:ar|al|ti|au|by|re|ve|length|tool|id):[^\]]*\]$/i.test(str)) return;
    const tag = str.match(/^\[offset:\s*([+-]?\d+)\s*\]$/i);
    if (tag) {
      if (advance !== undefined) problem(line, 'Use only one offset tag.');
      advance = integer(tag[1]!, -600000, 600000, 'LRC offset');
      return;
    }
    const times = [];
    const stamp = /\[(\d{1,3}):([0-5]\d)(?:[.:](\d{1,3}))?\]\s*/y;
    let pos = 0;
    for (let m = stamp.exec(str); m; m = stamp.exec(str)) {
      pos = stamp.lastIndex;
      times.push((Number(m[1]) * 60 + Number(m[2])) * 1000 + Number((m[3] ?? '').padEnd(3, '0')));
      if (times.length + stamps.length > maxCues) problem(line, 'Use up to 500 timestamps.');
    }
    const text = str.slice(pos);
    if (!times.length || /^\[\d+:/.test(text))
      problem(line, 'Start each line with [mm:ss.xx] or use SRT time ranges.');
    if (/<\d+:\d+/.test(text)) problem(line, 'Remove word timing tags to use line timing.');
    for (const time of times) stamps.push({ start: time, end: 0, text, line });
  });
  stamps.sort((a, b) => a.start - b.start);
  const cues: Cue[] = [];
  for (const stamp of stamps) {
    const previous = cues.at(-1);
    const start = stamp.start - (advance ?? 0);
    if (previous && start > previous.start) previous.end = Math.min(previous.end, start);
    if (!stamp.text) continue;
    if (previous?.start === start)
      problem(stamp.line, 'Two cues start together. Combine their text.');
    cues.push({ ...stamp, start, end: Infinity });
  }
  const last = cues.at(-1);
  if (last && last.end === Infinity) last.end = last.start + tail;
  return cues;
}
export function parse(p: Project) {
  if (p.source.length > sourceLimit) throw Error('Use up to 131,072 characters.');
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(p.source)) throw Error('Use plain UTF-8 text.');
  const offset = integer(p.offset, -600000, 600000, 'Offset');
  const lines = p.source.replace(/^\ufeff/, '').split(/\r\n?|\n/);
  const format = lines
    .find((l) => l.trim())
    ?.trim()
    .startsWith('[')
    ? 'LRC'
    : 'SRT';
  const cues = format === 'LRC' ? lrc(lines, integer(p.tail, 1, 60000, 'Last cue')) : srt(lines);
  if (!cues.length) throw Error('Add a timestamp and text to preview.');
  cues.sort((a, b) => a.start - b.start);
  cues.forEach((cue, i) => {
    cue.start += offset;
    cue.end += offset;
    if (cue.start < 0) problem(cue.line, 'Starts before zero. Increase the offset.');
    if (cue.end <= cue.start || cue.end > 14400000)
      problem(cue.line, 'End after the start and within four hours.');
    if (i && cues[i - 1]!.end > cue.start)
      problem(cue.line, 'Overlapping cues. End the earlier cue first.');
    if (cue.text.length > 320 || cue.text.split('\n').length > 3)
      problem(cue.line, 'Use up to three lines and 320 characters per cue.');
  });
  return { format, cues, duration: cues.at(-1)!.end };
}
function subtitleTime(ms: number) {
  const two = (value: number) => String(Math.floor(value)).padStart(2, '0');
  return `${two(ms / 3600000)}:${two((ms / 60000) % 60)}:${two((ms / 1000) % 60)},${String(ms % 1000).padStart(3, '0')}`;
}

// These problems require changing the selection or source, not the shift field.
export class SubtitleSelectionError extends Error {}

// The parser has already applied the LRC tag, tail duration and project offset.
// Shift only the selected range in the copy, preserving order and cue lengths.
export function subtitleCopy(cues: Cue[], first: number, last: number, shift: string) {
  const start = cues[first - 1];
  const end = cues[last - 1];
  if (!start || !end || first > last)
    throw new SubtitleSelectionError('Choose a first cue before or equal to the last cue.');
  const min = Math.max(-600000, (cues[first - 2]?.end ?? 0) - start.start);
  const max = Math.min(600000, (cues[last]?.start ?? 14400000) - end.end);
  const delta = integer(shift, -600000, 600000, 'Shift');
  if (delta < min || delta > max) {
    const reason =
      delta < min
        ? first === 1
          ? 'The first cue would start before zero.'
          : 'The range would overlap cue ' + (first - 1) + '.'
        : last === cues.length
          ? 'The last cue would end after four hours.'
          : 'The range would overlap cue ' + (last + 1) + '.';
    throw Error(
      reason + (min === max ? ' Include adjacent cues or use 0 ms.' : ` Use ${min} to ${max} ms.`),
    );
  }
  const rows = cues.map(({ start, end, text }, index) => {
    if (text.includes('-->') || /[\x7f-\x9f]/.test(text))
      throw new SubtitleSelectionError(
        `Cue ${index + 1} contains an arrow (-->) or control character. Remove it before exporting SRT.`,
      );
    const offset = index >= first - 1 && index < last ? delta : 0;
    return [start + offset, end + offset, text] as const;
  });
  const text = rows
    .map(
      ([from, to, line], i) =>
        `${i + 1}\r\n${subtitleTime(from)} --> ${subtitleTime(to)}\r\n${line.replaceAll('\n', '\r\n')}\r\n\r\n`,
    )
    .join('');
  if (new TextEncoder().encode(text).length > sourceLimit)
    throw new SubtitleSelectionError(
      'SRT exceeds 128 KiB. Shorten the text or split the project before exporting.',
    );
  return {
    text,
    packet: 'SRT\n' + JSON.stringify(rows),
    before: subtitleTime(start.start) + ' – ' + subtitleTime(end.end),
    after: subtitleTime(start.start + delta) + ' – ' + subtitleTime(end.end + delta),
  };
}

export function clock(t: number) {
  return (
    String(Math.floor(t / 60000)).padStart(2, '0') +
    ':' +
    ((t % 60000) / 1000).toFixed(3).padStart(6, '0')
  );
}
export function fade(c: Cue, p: Project) {
  return p.style === 'cut' ? 0 : Math.min(200, Math.floor((c.end - c.start) / 2));
}
export function alpha(c: Cue, t: number, p: Project) {
  if (t < c.start || t >= c.end) return 0;
  const f = fade(c, p);
  return f ? Math.min(1, (t - c.start) / f, (c.end - t) / f) : 1;
}
