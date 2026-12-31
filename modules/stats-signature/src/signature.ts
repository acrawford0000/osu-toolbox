export const modes = [
  { value: 'std', label: 'osu!' },
  { value: 'taiko', label: 'osu!taiko' },
  { value: 'catch', label: 'osu!catch' },
  { value: 'mania', label: 'osu!mania' },
];

export const layouts = [
  { value: 'full_stats', label: 'Full with Stats' },
  { value: 'full_skills', label: 'Full with Skills' },
  { value: 'mini', label: 'Mini' },
  { value: 'skills', label: 'Skills' },
];

export const presets = [
  { value: '333', label: 'Pink' },
  { value: '255', label: 'Purple' },
  { value: '200', label: 'Blue' },
  { value: '125', label: 'Green' },
  { value: '90', label: 'Lime' },
  { value: '45', label: 'Yellow' },
  { value: '20', label: 'Orange' },
  { value: '360', label: 'Red' },
];

export const formats = ['URL', 'Markdown', 'BBCode', 'HTML'].map((label) => ({
  label,
  value: label,
}));
export const sides = ['Top', 'Right', 'Bottom', 'Left'] as const;
export const dimensions = {
  full: { width: 550, height: 320, min: 12, max: 5817 },
  mini: { width: 400, height: 120, min: 6, max: 2999 },
  skills: { width: 400, height: 250, min: 6, max: 2999 },
};

export function defaults() {
  return {
    layout: 'full_stats',
    language: navigator.language.startsWith('zh') ? 'cn' : 'en',
    sizes: {
      full: { width: 550, height: 320 },
      mini: { width: 400, height: 120 },
      skills: { width: 400, height: 250 },
    },
    hue: 333,
    animation: true,
    round: false,
    blur: false,
    strength: 6,
    mirror: false,
    margins: { Top: 0, Right: 0, Bottom: 0, Left: 0 },
    memory: false,
    figures: false,
    cycle: false,
    tags: true,
    rank: 'global',
  };
}
export type Appearance = ReturnType<typeof defaults>;
export function sizeKey(layout: string): keyof typeof dimensions {
  return layout === 'mini' ? 'mini' : layout === 'skills' ? 'skills' : 'full';
}

// Upstream has independent limits on each edited axis (particularly Skills).
// Keep the derived axis proportional even when it exceeds its own editing limit.
export function resize(style: Appearance, axis: 'width' | 'height', value: number) {
  const key = sizeKey(style.layout);
  const { width, height } = dimensions[key];
  style.sizes[key] =
    axis === 'width'
      ? { width: value, height: Math.round((value * height) / width) }
      : { height: value, width: Math.round((value * width) / height) };
}

export function playerError(input: string) {
  if (!input.trim()) return 'Enter a username or UID.';
  if (!/^[\p{L}\p{N}_\[\] -]{1,32}$/u.test(input.trim()))
    return 'Use up to 32 letters, digits, spaces, brackets, hyphens or underscores.';
  return '';
}

export function signature(input: string, mode: string, style: Appearance) {
  if (playerError(input)) return;
  const player = encodeURIComponent(input.trim());
  const skills = style.layout === 'skills';
  const fullSkills = style.layout === 'full_skills';
  const params = [`user=${player}`, `mode=${mode}`];
  if (style.language === 'en') params.push('lang=en');
  if (style.blur) params.push('blur=' + style.strength);
  if (style.round) params.push('round_avatar=true');
  if (style.animation) params.push('animation=true');
  if (style.hue !== 333) params.push('hue=' + style.hue);
  if (style.layout === 'mini') params.push('mini=true');
  const key = sizeKey(style.layout);
  const size = style.sizes[key];
  if (size.width !== dimensions[key].width || size.height !== dimensions[key].height)
    params.push('w=' + size.width, 'h=' + size.height);
  const margins = sides.map((side) => style.margins[side]);
  if (margins.some(Boolean)) params.push('margin=' + margins.join(','));
  if (style.mirror) params.push('flop=true');
  if (fullSkills) {
    params.push('skills=true');
    if (style.cycle) params.push('cycleskillsstats=true');
    if (style.figures) params.push('skillfigures=true');
  }
  if ((fullSkills || skills) && style.memory) params.push('skillmemory=true');
  if (fullSkills && !style.tags) params.push('skilltags=false');
  if (skills && style.rank !== 'global') params.push('ranking_display=' + style.rank);
  const url = 'https://osu-sig.s23.moe/' + (skills ? 'skills' : 'card') + '?' + params.join('&');
  const profile = 'https://osu.ppy.sh/u/' + player;
  const markdown = `![osu! signature card](${url})`;
  const bbcode = `[img]${url}[/img]`;
  const html = `<img src="${url}" />`;
  const outputs: Record<string, string> = {
    URL: url,
    Markdown: markdown,
    'Linked Markdown': `[${markdown}](${profile})`,
    BBCode: bbcode,
    'Linked BBCode': `[url=${profile}]${bbcode}[/url]`,
    HTML: html,
    'Linked HTML': `<a href="${profile}">${html}</a>`,
  };
  return { url, outputs };
}
