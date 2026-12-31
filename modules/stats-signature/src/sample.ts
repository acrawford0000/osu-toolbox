import { dimensions, modes, sizeKey, type Appearance } from './signature';

// A local illustration, never an embedded response or a real player's profile.
export function sample(style: Appearance, mode: string) {
  const key = sizeKey(style.layout);
  const { width, height } = dimensions[key];
  const mini = key === 'mini',
    skills = key === 'skills',
    fullSkills = style.layout === 'full_skills';
  const cn = style.language === 'cn';
  const accent = `hsl(${style.hue},90%,79%)`;
  const tone = (light: number, saturation = 16) => `hsl(${style.hue},${saturation}%,${light}%)`;
  const label = (
    x: number,
    y: number,
    s: string,
    size = 13,
    weight = 500,
    fill = 'white',
    anchor = 'start',
  ) =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}">${s}</text>`;
  const stars = Array.from(
    { length: 63 },
    (_, i) =>
      `<circle cx="${(i * 137) % 550}" cy="${(i * i) % 87}" r="${((i % 3) + 1) * 0.4}" fill="white" opacity=".65"/>`,
  ).join('');
  const banner = skills ? 65 : 120;
  const avatar = skills ? 49 : mini ? 68 : 82;
  const left = skills ? 10 : mini ? 14 : 20;
  const x = left + avatar + 15;
  const name = modes.find((m) => m.value === mode)?.label ?? 'osu!';
  const metrics = (
    cn
      ? ['全球排名', '国家排名', '表现分', '准确率', '游玩次数', '最高连击']
      : ['Global rank', 'Country rank', 'Performance', 'Accuracy', 'Play count', 'Max combo']
  )
    .map((title, i) => {
      const x = 22 + (i % 3) * 174,
        y = 148 + Math.floor(i / 3) * 56;
      return (
        label(x, y, title, 13, 500, tone(92, 48)) +
        label(
          x,
          y + 24,
          ['#18,426', '#812', '6,428 pp', '98.64%', '32,781', '2,146×'][i]!,
          21,
          700,
          i === 2 ? accent : 'white',
        )
      );
    })
    .join('');
  const grades = ['SS', 'SS', 'S', 'S', 'A']
    .map(
      (g, i) =>
        label(
          22 + i * 107,
          275,
          g,
          14,
          800,
          ['#dadcf7', '#ffde86', '#dadcf7', '#ffde86', '#8bf0af'][i],
        ) + label(50 + i * 107, 275, ['14', '53', '192', '674', '1,382'][i]!),
    )
    .join('');
  const stats = `<rect y="120" width="550" height="132" fill="${tone(22)}"/>${metrics}${grades}
    ${label(22, 305, cn ? '游戏时间    428 小时' : 'Play time    428 h')}${label(258, 305, cn ? '等级 98' : 'Level 98')}
    <rect x="324" y="296" width="145" height="6" rx="3" fill="${tone(11)}"/><rect x="324" y="296" width="99" height="6" rx="3" fill="${accent}"/>${label(493, 305, '68%')}`;
  const values = [82, 66, 86, 58, 73, 91];
  const labels = cn
    ? ['耐力', '速度', '精准度', style.memory ? '记忆' : '反应', '瞄准', '阅读']
    : ['Stamina', 'Speed', 'Precision', style.memory ? 'Memory' : 'Reaction', 'Aim', 'Reading'];
  function point(i: number, r: number) {
    const a = (i * Math.PI) / 3;
    return [139 + Math.sin(a) * r, 96 - Math.cos(a) * r];
  }
  const polygon = (scale: number, filled = false) =>
    `<polygon points="${values.map((n, i) => point(i, scale * (filled ? n / 100 : 1)).join(',')).join(' ')}" stroke="${accent}" stroke-opacity="${filled ? 1 : 0.32}" fill="${filled ? accent : 'none'}" fill-opacity=".34"/>`;
  const chart = `<g transform="translate(0 ${banner})">${polygon(23)}${polygon(46)}${polygon(66)}${polygon(66, true)}
    ${labels
      .map((t, i) => {
        const [x, y] = point(i, 80);
        return label(
          x!,
          y! + 4,
          t + (fullSkills && style.figures ? ' ' + values[i] : ''),
          12,
          500,
          'white',
          'middle',
        );
      })
      .join('')}
    ${label(273, 57, skills && style.rank === 'country' ? (cn ? '国家排名' : 'Country rank') : cn ? '全球排名' : 'Global rank', 14)}
    ${label(273, 87, skills && style.rank === 'country' ? '#812' : '#18,426', 24, 700, accent)}
    ${label(273, 120, cn ? '表现分' : 'Performance', 14)}${label(273, 148, '6,428 pp', 21, 700)}
    ${fullSkills && style.tags ? label(408, 87, cn ? '速度型' : 'Speed', 18, 700, accent) : ''}</g>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" font-family="Inter Variable,Segoe UI,sans-serif">
    <defs><clipPath id="outer"><rect width="${width}" height="${height}" rx="15"/></clipPath>
    <clipPath id="avatar"><rect width="80" height="80" rx="${style.round ? 40 : 12}"/></clipPath>
    <linearGradient id="sky" x2="1" y2=".2"><stop stop-color="#211a39"/><stop offset="1" stop-color="${tone(61, 56)}"/></linearGradient>
    <filter id="blur"><feGaussianBlur stdDeviation="${Math.min(style.strength, 18)}"/></filter></defs>
    <g clip-path="url(#outer)"><rect width="100%" height="100%" fill="${tone(17)}"/>
    <g transform="translate(${style.mirror ? width : 0} 0) scale(${((style.mirror ? -1 : 1) * width) / 550} ${banner / 120})" filter="${style.blur ? 'url(#blur)' : 'none'}">
    <rect width="550" height="120" fill="url(#sky)"/><circle cx="438" cy="54" r="38" fill="#ffceb4"/>${stars}
    <path fill="#874775" d="M0 85L120 64 180 83 290 45 362 77 403 56 452 82 530 31 550 45V120H0"/>
    <path fill="#492d56" d="M0 57L100 88 256 60 320 89 370 67 430 98 490 71 550 58V120H0"/>
    <path fill="#281e39" d="M0 98Q140 60 295 108Q395 119 550 76V120H0"/></g>
    <g transform="translate(${left} ${skills ? 8 : mini ? 14 : 20}) scale(${avatar / 80})" clip-path="url(#avatar)">
    <rect width="80" height="80" fill="#ffb6ca"/><path d="M9 58L14 14 33 29H48L67 14 72 58Q40 88 9 58" fill="#31243e"/><path d="M19 47Q24 40 29 47M51 47Q56 40 61 47M36 52Q40 58 44 52" stroke="#ffdbbd" stroke-width="3" fill="none" stroke-linecap="round"/><path fill="#fff" d="M40 8L42 15 49 17 42 19 40 26 38 19 31 17 38 15Z"/></g>
    <g stroke="#211a39" stroke-width="2" paint-order="stroke">
    ${label(x, skills ? 29 : mini ? 41 : 58, 'KiriLoop', skills ? 20 : 26, 700)}
    ${label(x, skills ? 49 : mini ? 64 : 84, (cn ? '日本' : 'Japan') + '　·　' + name, 14)}
    </g>
    ${mini ? label(16, 106, '#18,426　 ·　6,428 pp　 ·　98.64%', 16, 700) : fullSkills || skills ? chart : stats}
    </g></svg>`;
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}
