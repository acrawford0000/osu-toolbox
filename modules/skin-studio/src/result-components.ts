import type { Beatmap, Replay, Skin } from '@osu-toolbox/module-replay-viewer/desktop';
import type { Placement } from './layout-geometry';
import type { Grade } from './results';

// Representative logical sizes for native auto-sized controls. Never serialize these to the skin.
const sizes = new Map<string, [number, number]>([
  ['ArgonBeatmapInfoPanel', [660, 155]],
  ['ArgonPlayerInfoPanel', [640, 68]],
  ['ArgonTotalScorePanel', [620, 108]],
  ['ArgonScoreStatisticsGrid', [555, 246]],
  ['ArgonScoreRankDisplay', [540, 540]],
  ['LegacyRankingGrade', [290, 270]],
  ['LegacyRankingPanel', [530, 365]],
  ['LegacyRankingPerfectIndicator', [220, 96]],
  ['LegacyRankingHealthGraph', [360, 94]],
  ['LegacyRankingRetryButton', [210, 66]],
  ['LegacyRankingWatchReplayButton', [210, 66]],
  ['LegacyOnlineRankingButton', [210, 66]],
  ['SkinnableModDisplay', [210, 52]],
]);

export function resultSize(name: string, width: number) {
  if (name === 'ArgonResultsFooter') return [width, 50] as const;
  if (name === 'LegacyRankingBackgroundOverlay') return [width, 768] as const;
  return sizes.get(name);
}

const attributes = [
  'Username',
  'TotalScore',
  'MaxCombo',
  'Accuracy',
  'Date',
  'PP',
  'Rank',
  'Mods',
  'MaxPP',
];
function modsText(replay: Replay) {
  return (
    replay.lazer?.mods?.map((m) => m.acronym).join(' ') ||
    (replay.auto ? 'Auto' : replay.mods ? 'Mods enabled' : 'No mods')
  );
}

export function scoreText(
  settings: Record<string, unknown> | undefined,
  grade: string,
  replay?: Replay | null,
) {
  const values = replay
    ? [
        replay.auto ? 'Auto' : replay.player,
        (replay.auto ? 872400 : replay.score).toLocaleString(),
        (replay.auto ? 512 : replay.combo).toLocaleString() + '×',
        (replay.accuracy ?? 98.72).toFixed(2) + '%',
        replay.date || '—',
        replay.lazer?.pp?.toFixed(2) ?? '—',
        grade.replace('H', '').replace('X', 'SS'),
        modsText(replay),
        '—',
      ]
    : [];
  const selected =
    typeof settings?.attribute === 'string'
      ? attributes.indexOf(settings.attribute)
      : Number(settings?.attribute ?? 0);
  const template =
    typeof settings?.template === 'string' ? settings.template.slice(0, 1024) : '{Label}: {Value}';
  return template.replace(/\{([a-zA-Z]+)\}/g, (original: string, key: string) => {
    const index =
      key === 'Label' || key === 'Value' ? selected : attributes.indexOf(key.replace(/Label$/, ''));
    const name = attributes[index];
    if (!name) return original;
    return key.endsWith('Label')
      ? name.replace(/([a-z])([A-Z])/g, '$1 $2')
      : (values[index] ?? '—');
  });
}

export type ScorePreview = { skin: Skin; map: Beatmap; grade: Grade; replay: Replay };

export function drawResultComponent(
  ctx: CanvasRenderingContext2D,
  item: Placement,
  data: ScorePreview,
) {
  const name = item.layer.name;
  if (!resultSize(name, item.stage.width)) return false;
  const { skin, map, replay, grade } = data;
  const { x, y, width: w, height: h } = item.area;
  if (!w || !h) return true;
  ctx.save();
  ctx.translate(x, y);
  ctx.beginPath();
  ctx.rect(0, 0, w, h);
  ctx.clip();
  const accent = skin.colors[0] ?? '#f38bb8';
  const score = (replay.auto ? 872400 : replay.score).toLocaleString();
  const accuracy = (replay.accuracy ?? 98.72).toFixed(2) + '%';
  const combo = (replay.auto ? 512 : replay.combo).toLocaleString() + '×';
  const mods = modsText(replay);
  function label(text: string, left: number, top: number, size: number, color = '#fff', max = 0.9) {
    ctx.font = '650 ' + size + 'px "Inter Variable", Inter, sans-serif';
    ctx.fillStyle = color;
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillText(text, left * w, top * h, max * w);
  }
  function image(key: string) {
    const sprite = skin.images[key.toLowerCase()];
    if (!sprite?.naturalWidth || !sprite.naturalHeight) return false;
    const scale = Math.min(w / sprite.naturalWidth, h / sprite.naturalHeight);
    const width = sprite.naturalWidth * scale,
      height = sprite.naturalHeight * scale;
    ctx.drawImage(sprite, (w - width) / 2, (h - height) / 2, width, height);
    return true;
  }
  function panel() {
    ctx.fillStyle = 'rgba(15,22,42,.89)';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = accent;
    ctx.fillRect(0, 0, 4, h);
  }
  switch (name) {
    case 'LegacyRankingBackgroundOverlay':
      ctx.fillStyle = 'rgba(0,0,0,.4)';
      ctx.fillRect(0, 0, w, h);
      break;
    case 'ArgonBeatmapInfoPanel':
      panel();
      label(map.artist, 0.05, 0.2, 22, accent);
      label(map.title, 0.05, 0.5, 39);
      label(map.version, 0.05, 0.82, 22);
      break;
    case 'ArgonPlayerInfoPanel':
      panel();
      label(replay.auto ? 'Auto' : replay.player, 0.05, 0.5, 26, '#fff', 0.56);
      label(mods, 0.65, 0.5, 20, accent, 0.32);
      break;
    case 'SkinnableModDisplay':
      label(mods, 0.05, 0.5, 21);
      break;
    case 'ArgonTotalScorePanel':
      panel();
      label('Total score', 0.05, 0.23, 21, accent);
      label(score, 0.05, 0.64, 49);
      break;
    case 'LegacyRankingPanel':
    case 'ArgonScoreStatisticsGrid': {
      const legacy = name === 'LegacyRankingPanel';
      if (!legacy || !image('ranking-panel')) panel();
      label(legacy ? score : 'Statistics', 0.06, 0.14, 34);
      const hits = replay.hits;
      const rows = [
        ['Accuracy', accuracy],
        ['Max combo', combo],
        ['300', hits?.n300 ?? '—'],
        ['100', hits?.n100 ?? '—'],
        ['50', hits?.n50 ?? '—'],
        ['Miss', replay.misses],
      ];
      for (const [i, [key, value]] of rows.entries()) {
        const left = 0.06 + (i % 2) * 0.46,
          top = 0.34 + Math.floor(i / 2) * 0.25;
        label(String(key), left, top, 16, accent, 0.4);
        label(String(value), left, top + 0.105, 24, '#fff', 0.4);
      }
      break;
    }
    case 'LegacyRankingGrade':
    case 'ArgonScoreRankDisplay':
      if (name === 'ArgonScoreRankDisplay' || !image('ranking-' + grade)) {
        const letter = grade.replace('H', '').replace('X', 'SS');
        ctx.fillStyle = grade.endsWith('H') ? '#ecf1ff' : accent;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.font = '800 ' + h * 0.65 + 'px "Inter Variable", Inter, sans-serif';
        ctx.fillText(letter, w / 2, h / 2, w * 0.88);
      }
      break;
    case 'LegacyRankingHealthGraph': {
      if (!image('ranking-graph')) panel();
      const graph = replay.lifeGraph;
      const start = graph?.[0]?.[0] ?? 0;
      const duration = (graph?.at(-1)?.[0] ?? 0) - start;
      if (!graph || duration <= 0) label('Health data unavailable', 0.05, 0.5, 18);
      else {
        ctx.beginPath();
        for (let i = 0; i < graph.length; i += Math.max(1, Math.ceil(graph.length / 512))) {
          const [time, health] = graph[i]!;
          ctx.lineTo((w * (time - start)) / duration, h * (1 - health));
        }
        ctx.strokeStyle = accent;
        ctx.lineWidth = 2;
        ctx.stroke();
      }
      break;
    }
    case 'LegacyRankingPerfectIndicator':
      if (!image('ranking-perfect')) label('Perfect', 0.05, 0.5, 42, accent);
      break;
    case 'LegacyRankingRetryButton':
      if (!image('pause-retry')) {
        panel();
        label('Retry', 0.08, 0.5, 23);
      }
      break;
    case 'LegacyRankingWatchReplayButton':
      if (!image('pause-replay')) {
        panel();
        label('Watch replay', 0.08, 0.5, 23);
      }
      break;
    case 'LegacyOnlineRankingButton':
      panel();
      label('Online ranking', 0.08, 0.5, 23);
      break;
    case 'ArgonResultsFooter':
      panel();
      label('Back', 0.025, 0.5, 20);
      label('Watch replay     Retry', 0.73, 0.5, 20, '#fff', 0.24);
      break;
  }
  ctx.restore();
  return true;
}
