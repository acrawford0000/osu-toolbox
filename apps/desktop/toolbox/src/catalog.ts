import { defaultShortcuts, type HomeApp } from '@osu-toolbox/ui';

export const apps: (HomeApp & { summary: string; carouselOrder: number })[] = [
  {
    summary: 'Find near misses and compare personal bests.',
    title: 'Score Explorer',
    icon: 'ChartNoAxesCombined',
    description:
      'Find near misses, compare personal bests and follow your progress across osu!stable and osu!lazer.',
    href: '#score-explorer',
    id: 'score-explorer',
    carouselOrder: 50,
    illustration: 'scores',
    caption: 'Browse your best plays',
    group: 'Track progress',
  },
  {
    summary: 'Compare player stats across four game modes.',
    title: 'Player Progress',
    icon: 'ChartLine',
    illustration: 'chart',
    description:
      'Chart player stats over time with saved osu!track history across all four game modes.',
    href: '#chart',
    id: 'chart',
    carouselOrder: 110,
    caption: 'Compare players over time',
    group: 'Track progress',
  },
  {
    summary: 'Create a profile card and copy its embed code.',
    title: 'Stats Signature',
    icon: 'UserRound',
    illustration: 'chart',
    description: 'Customize a dynamic osu! signature and share a link, Markdown, BBCode or HTML.',
    href: '#stats-signature',
    id: 'stats-signature',
    carouselOrder: 105,
    caption: 'Share your player stats',
    group: 'Track progress',
  },
  {
    summary: 'Check timing and compare map difficulties.',
    title: 'Mapset Verifier',
    icon: 'Layers',
    illustration: 'timing',
    description:
      'Check saved beatmaps, inspect timing conflicts and compare difficulties across an entire mapset.',
    href: '#mapset-verifier',
    id: 'mapset-verifier',
    carouselOrder: 20,
    caption: 'Check a mapset',
    group: 'Explore maps',
  },
  {
    summary: 'Browse installed maps by mode or gameplay tag.',
    title: 'Beatmap Explorer',
    icon: 'Map',
    illustration: 'atlas',
    description:
      'Explore every installed difficulty by mode and gameplay tag, including maps you haven’t played.',
    href: '#beatmap-explorer',
    id: 'beatmap-explorer',
    carouselOrder: 30,
    caption: 'Discover installed maps',
    group: 'Explore maps',
  },
  {
    summary: 'Find maps that fit your top plays and estimate PP.',
    title: 'PP Recommender',
    icon: 'Sparkles',
    illustration: 'scores',
    description:
      'Compare recommended difficulties, gameplay patterns and estimated PP for a specific play.',
    href: '#pp-recommender',
    id: 'pp-recommender',
    carouselOrder: 35,
    caption: 'Find your next difficulty',
    group: 'Explore maps',
  },
  {
    summary: 'Watch, loop or compare two attempts.',
    title: 'Replay Viewer',
    icon: 'CirclePlay',
    illustration: 'replay',
    description:
      'Watch a replay, loop a tricky section or compare two attempts on the same beatmap.',
    href: '#replay-viewer',
    id: 'replay-viewer',
    carouselOrder: 60,
    caption: 'Watch & compare plays',
    group: 'Review plays',
  },
  {
    summary: 'Find online scores and save their replays.',
    title: 'Score Downloader',
    icon: 'Download',
    illustration: 'download',
    description: 'Explore best, pinned and #1 scores. Save replays or watch them in Replay Viewer.',
    href: '#score-downloader',
    id: 'score-downloader',
    carouselOrder: 100,
    caption: 'Download online scores',
    group: 'Review plays',
  },
  {
    summary: 'Preview hit circle timing and undo edits.',
    title: 'Mapping tools',
    icon: 'SlidersHorizontal',
    illustration: 'timing',
    description:
      'Shift hit circles in a saved difficulty. Compare times, apply to a Toolbox copy and restore backups.',
    href: '#mapping-tools',
    id: 'mapping-tools',
    carouselOrder: 89,
    caption: 'Adjust hit circle timing',
    group: 'Create',
  },
  {
    summary: 'Mix skin elements and preview them in motion.',
    title: 'Skin Studio',
    icon: 'Palette',
    illustration: 'studio',
    description:
      'Build a skin for stable or lazer, mix favorite elements and compare the results in motion.',
    href: '#skin-studio',
    id: 'skin-studio',
    carouselOrder: 80,
    caption: 'Edit and preview skins',
    group: 'Create',
  },
  {
    summary: 'Organize collections and restore backups.',
    title: 'Collection Manager',
    icon: 'List',
    illustration: 'collections',
    description:
      'Organize local copies of stable and lazer collections. Preview maps, review changes and restore backups.',
    href: '#collection-manager',
    id: 'collection-manager',
    carouselOrder: 40,
    caption: 'Organize your maps',
    group: 'Explore maps',
  },
  {
    summary: 'Check earned medals and find your next goal.',
    title: 'Medal Browser',
    icon: 'Trophy',
    illustration: 'medals',
    description:
      'Browse medals, check earned dates and find the next challenge for your default player.',
    href: '#medal-browser',
    id: 'medal-browser',
    carouselOrder: 90,
    caption: 'Track your medals',
    group: 'Track progress',
  },
  {
    illustration: 'recordings',
    summary: 'Find local recordings and duplicate copies.',
    title: 'Replay Manager',
    icon: 'List',
    description:
      'Find local recordings, inspect identical copies and save favorites across installations.',
    href: '#replay-manager',
    id: 'replay-manager',
    carouselOrder: 70,
    caption: 'Manage recordings',
    group: 'Review plays',
  },
  {
    illustration: 'collections',
    title: 'Beatmap Sync',
    summary: 'Compare stable and lazer libraries before copying.',
    description:
      'Preview missing beatmaps, duplicate copies and conflicting revisions in both directions. Check estimated file sizes without changing game files.',
    icon: 'Repeat2',
    href: '#beatmap-sync',
    id: 'beatmap-sync',
    carouselOrder: 15,
    caption: 'Compare libraries',
    group: 'Explore maps',
  },
  {
    illustration: 'audit',
    summary: 'Check for missing files and changed maps.',
    title: 'Beatmap Auditor',
    icon: 'CircleCheck',
    description:
      'Check indexed beatmaps for missing files, changed revisions and matching copies across installations.',
    href: '#beatmap-auditor',
    id: 'beatmap-auditor',
    carouselOrder: 10,
    caption: 'Check local files',
    group: 'Explore maps',
  },
  {
    summary: 'Turn timed text into storyboard sprites.',
    title: 'Lyrics to Storyboard Generator',
    icon: 'TextCursorInput',
    illustration: 'lyrics',
    description:
      'Edit LRC or SRT timing, preview each line and export an osu! storyboard with its images.',
    href: '#lyric-storyboard',
    id: 'lyric-storyboard',
    carouselOrder: 83,
    caption: 'Create a lyric storyboard',
    group: 'Create',
  },
  {
    summary: 'Find strengths and check your jump aim.',
    title: 'Playstyle Analyzer',
    icon: 'Crosshair',
    description:
      'Explore strengths and practice areas from saved scores. Check jump aim and compare tablet areas with local replays.',
    href: '#playstyle-analyzer',
    id: 'playstyle-analyzer',
    carouselOrder: 42,
    illustration: 'skills',
    caption: 'Explore your playstyle',
    group: 'Track progress',
  },
  {
    summary: 'Run a match and show a live scoreboard.',
    title: 'Tournament Client',
    icon: 'Trophy',
    illustration: 'tournament',
    description:
      'Record map scores, manage a best-of series and open a separate scoreboard for your stream.',
    href: '#tournament-client',
    id: 'tournament-client',
    carouselOrder: 88,
    caption: 'Run a live match',
    group: 'Create',
  },
  {
    summary: 'Show live PP, accuracy and combo.',
    title: 'PP Counter',
    icon: 'Monitor',
    illustration: 'timing',
    description: 'Choose a live desktop overlay, connect to tosu and manage JKPS themes.',
    href: '#pp-counter',
    id: 'pp-counter',
    carouselOrder: 89,
    caption: 'Show live performance',
    group: 'Create',
  },
];
export const homeLayouts = [
  { value: 'carousel', label: 'Carousel with app previews' },
  { value: 'groups', label: 'Compact cards by task' },
  { value: 'cards', label: 'Compact cards' },
  { value: 'shortcuts', label: 'Four shortcuts' },
] as const;
export type HomeLayout = (typeof homeLayouts)[number]['value'];
export interface HomePreferences {
  layout: HomeLayout;
  favorites: string[];
  shortcuts: string[];
}
const key = 'osu-toolbox.home.v1';

export function validLayout(value: unknown): HomeLayout {
  return homeLayouts.find((layout) => layout.value === value)?.value ?? 'carousel';
}

function knownIds(raw: unknown) {
  return Array.isArray(raw)
    ? [...new Set(raw.filter((id): id is string => apps.some((app) => app.id === id)))]
    : [...defaultShortcuts];
}

export function readHome(): HomePreferences {
  let saved: Partial<HomePreferences> = {};
  try {
    saved = JSON.parse(localStorage.getItem(key) ?? '{}') ?? {};
  } catch {
    /* The in-memory selection still works when storage is blocked. */
  }
  const pins = knownIds(saved.shortcuts).slice(0, 4);
  return {
    layout: validLayout(saved.layout),
    favorites: knownIds(saved.favorites),
    shortcuts: pins.length ? pins : [...defaultShortcuts],
  };
}

export function saveHome(prefs: HomePreferences) {
  try {
    localStorage.setItem(key, JSON.stringify(prefs));
    return true;
  } catch {
    return false;
  }
}
