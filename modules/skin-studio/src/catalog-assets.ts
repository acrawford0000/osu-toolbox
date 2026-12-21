import type { Entry, Scene } from './catalog';

const reference = 'https://osu.ppy.sh/wiki/en/Skinning/';
const modeSources = ['osu%21', 'osu%21taiko', 'osu%21catch', 'osu%21mania'];
type ArtGroup = [group: string, mode: number | undefined, keys: string, scene?: Scene];
// File stems documented by the interface and four ruleset references above.
// Unlisted assets and nonstandard skin.ini prefixes remain available as custom files.
const artGroups: ArtGroup[] = [
  // Interface
  ['Main menu', undefined, 'menu-background welcome_text menu-snow', 'menu'],
  ['Button', undefined, 'button-left button-middle button-right'],
  ['Cursor', undefined, 'cursor cursormiddle cursor-smoke cursortrail cursor-ripple'],
  [
    'Mod icons',
    undefined,
    'selection-mod-autoplay selection-mod-cinema selection-mod-doubletime selection-mod-easy selection-mod-fadein selection-mod-flashlight selection-mod-halftime selection-mod-hardrock selection-mod-hidden selection-mod-key1 selection-mod-key2 selection-mod-key3 selection-mod-key4 selection-mod-key5 selection-mod-key6 selection-mod-key7 selection-mod-key8 selection-mod-key9 selection-mod-keycoop selection-mod-mirror selection-mod-nightcore selection-mod-nofail selection-mod-perfect selection-mod-random selection-mod-relax selection-mod-relax2 selection-mod-scorev2 selection-mod-spunout selection-mod-suddendeath selection-mod-target selection-mod-freemodallowed selection-mod-touchdevice',
    'song-select',
  ],
  ['Offset wizard', undefined, 'options-offset-tick'],
  [
    'Playfield',
    undefined,
    'play-skip play-unranked play-warningarrow arrow-pause arrow-warning masking-border multi-skipped section-fail section-pass',
    'gameplay',
  ],
  ['Countdown', undefined, 'count1 count2 count3 go ready', 'gameplay'],
  ['Hit bursts', undefined, 'hit0 hit50 hit100 hit100k hit300 hit300g hit300k', 'gameplay'],
  ['Input overlay', undefined, 'inputoverlay-background inputoverlay-key', 'gameplay'],
  [
    'Pause screen',
    undefined,
    'pause-overlay fail-background pause-back pause-continue pause-replay pause-retry',
    'gameplay',
  ],
  [
    'Scorebar',
    undefined,
    'scorebar-bg scorebar-colour scorebar-ki scorebar-kidanger scorebar-kidanger2 scorebar-marker',
    'gameplay',
  ],
  [
    'Score numbers',
    undefined,
    'score-0 score-1 score-2 score-3 score-4 score-5 score-6 score-7 score-8 score-9 score-comma score-dot score-percent score-x score-pp',
    'gameplay',
  ],
  [
    'Ranking grades',
    undefined,
    'ranking-XH ranking-XH-small ranking-X ranking-X-small ranking-SH ranking-SH-small ranking-S ranking-S-small ranking-A ranking-A-small ranking-B ranking-B-small ranking-C ranking-C-small ranking-D ranking-D-small',
    'results',
  ],
  [
    'Ranking screen',
    undefined,
    'ranking-accuracy ranking-graph ranking-maxcombo ranking-panel ranking-perfect ranking-title ranking-replay ranking-retry ranking-winner',
    'results',
  ],
  [
    'Score entry',
    undefined,
    'scoreentry-0 scoreentry-1 scoreentry-2 scoreentry-3 scoreentry-4 scoreentry-5 scoreentry-6 scoreentry-7 scoreentry-8 scoreentry-9 scoreentry-comma scoreentry-dot scoreentry-percent scoreentry-x',
    'song-select',
  ],
  [
    'Song selection',
    undefined,
    'menu-back menu-button-background rank-forum selection-mode selection-mode-over selection-mods selection-mods-over selection-random selection-random-over selection-options selection-options-over selection-tab songselect-bottom songselect-top star star2',
    'song-select',
  ],
  [
    'Mode select',
    undefined,
    'mode-osu mode-taiko mode-fruits mode-mania mode-osu-med mode-taiko-med mode-fruits-med mode-mania-med mode-osu-small mode-taiko-small mode-fruits-small mode-mania-small',
    'song-select',
  ],
  // osu!
  ['Comboburst', 0, 'comboburst', 'gameplay'],
  [
    'Default Numbers',
    0,
    'default-0 default-1 default-2 default-3 default-4 default-5 default-6 default-7 default-8 default-9',
    'gameplay',
  ],
  [
    'Hit circles',
    0,
    'approachcircle hitcircle hitcircleoverlay hitcircleselect followpoint lighting',
    'gameplay',
  ],
  [
    'Slider',
    0,
    'sliderstartcircle sliderstartcircleoverlay sliderendcircle sliderendcircleoverlay reversearrow sliderfollowcircle sliderb sliderb-nd sliderb-spec sliderpoint10 sliderpoint30 sliderscorepoint',
    'gameplay',
  ],
  ['Spinner', 0, 'spinner-approachcircle spinner-rpm spinner-clear spinner-spin', 'gameplay'],
  ['Spinner (old)', 0, 'spinner-background spinner-circle spinner-metre spinner-osu', 'gameplay'],
  [
    'Spinner (new)',
    0,
    'spinner-glow spinner-bottom spinner-top spinner-middle2 spinner-middle',
    'gameplay',
  ],
  ['Particles', 0, 'particle50 particle100 particle300', 'gameplay'],
  // osu!catch
  [
    'Catcher',
    2,
    'fruit-catcher-idle fruit-catcher-fail fruit-catcher-kiai fruit-ryuuta',
    'gameplay',
  ],
  ['Comboburst', 2, 'comboburst-fruits', 'gameplay'],
  [
    'Fruits',
    2,
    'lighting fruit-pear fruit-pear-overlay fruit-grapes fruit-grapes-overlay fruit-apple fruit-apple-overlay fruit-orange fruit-orange-overlay fruit-bananas fruit-bananas-overlay fruit-drop fruit-drop-overlay',
    'gameplay',
  ],
  // osu!mania
  [
    'Hit Bursts',
    3,
    'mania-hit0 mania-hit50 mania-hit100 mania-hit200 mania-hit300 mania-hit300g',
    'gameplay',
  ],
  ['Comboburst', 3, 'comboburst-mania', 'gameplay'],
  ['Keys', 3, 'mania-key1 mania-key1D mania-key2 mania-key2D mania-keyS mania-keySD', 'gameplay'],
  ['Notes', 3, 'mania-note1 mania-note2 mania-noteS', 'gameplay'],
  ['Head', 3, 'mania-note1H mania-note2H', 'gameplay'],
  ['Body', 3, 'mania-note1L mania-note2L mania-noteSL', 'gameplay'],
  ['Tail', 3, 'mania-note1T mania-note2T mania-noteST', 'gameplay'],
  [
    'Stage',
    3,
    'mania-stage-left mania-stage-right mania-stage-bottom mania-stage-light mania-stage-hint mania-warningarrow',
    'gameplay',
  ],
  ['Lighting', 3, 'lightingL lightingN', 'gameplay'],
  // osu!taiko
  ['Pippidon', 1, 'pippidonclear pippidonfail pippidonidle pippidonkiai', 'gameplay'],
  [
    'Hit Bursts',
    1,
    'taiko-hit0 taiko-hit100 taiko-hit100k taiko-hit300 taiko-hit300k taiko-hit300g',
    'gameplay',
  ],
  [
    'Notes',
    1,
    'taikobigcircle taikobigcircleoverlay taikohitcircle taikohitcircleoverlay approachcircle taiko-glow lighting',
    'gameplay',
  ],
  ['Playfield (upper half)', 1, 'taiko-slider taiko-slider-fail taiko-flower-group', 'gameplay'],
  [
    'Playfield (lower half)',
    1,
    'taiko-bar-left taiko-drum-inner taiko-drum-outer taiko-bar-right taiko-bar-right-glow',
    'gameplay',
  ],
  ['Playfield (lower half)', 1, 'taiko-barline', 'gameplay'],
  ['Drumrolls', 1, 'taiko-roll-middle taiko-roll-end sliderscorepoint', 'gameplay'],
  ['Shaker', 1, 'spinner-warning spinner-circle spinner-approachcircle', 'gameplay'],
  ['Slider miss indicators', 0, 'sliderendmiss slidertickmiss', 'gameplay'],
  [
    'Score numbers',
    undefined,
    'combo-0 combo-1 combo-2 combo-3 combo-4 combo-5 combo-6 combo-7 combo-8 combo-9 combo-x',
    'gameplay',
  ],
];

const names: Record<string, string> = {
  cursormiddle: 'Cursor centre',
  cursortrail: 'Cursor trail',
  'menu-button-background': 'Song tile background',
  'selection-mode': 'Mode menu button',
  'selection-mods': 'Mods menu button',
  'songselect-top': 'Song selection header',
  'songselect-bottom': 'Song selection footer',
  'rank-forum': 'Beatmap details button',
  'scorebar-bg': 'Health bar background',
  'scorebar-colour': 'Health bar fill',
  'scorebar-ki': 'Health bar marker',
  'scorebar-kidanger': 'Health bar marker at low health',
  'scorebar-kidanger2': 'Health bar marker at critical health',
  welcome_text: 'Welcome screen text',
  'spinner-metre': 'Classic spinner meter',
  hitcircle: 'Hit circle',
  hitcircleoverlay: 'Hit circle overlay',
  approachcircle: 'Approach circle',
  followpoint: 'Follow point',
  reversearrow: 'Slider repeat arrow',
  sliderfollowcircle: 'Slider follow circle',
  sliderb: 'Slider ball',
  lightingn: 'Mania tap note lighting',
  lightingl: 'Mania hold note lighting',
  'normal-hitnormal': 'Normal hit',
  'normal-hitclap': 'Normal clap',
  'normal-hitfinish': 'Normal finish',
  'normal-hitwhistle': 'Normal whistle',
};
const descriptions: Record<string, string> = {
  'scorebar-bg': 'Decorative health meter backing. The client positions it at a fixed origin.',
  'scorebar-colour': 'Health meter artwork cropped to the active health amount.',
  'menu-background':
    'Cover art shown behind the main menu when the client permits custom backgrounds.',
  'menu-button-background': 'Scalable backing for beatmap rows in stable Song Select.',
  'selection-mode': 'Opens the ruleset menu. The hover texture uses the -over suffix.',
  'selection-mods': 'Opens the mod picker. Each modifier has its own selection-mod icon.',
  'ranking-retry': 'Result screen retry button. The pause retry artwork is the fallback.',
  'ranking-replay': 'Result screen watch replay button. The pause replay artwork is the fallback.',
  sliderendmiss: 'Marker for a missed slider end in lazer.',
  slidertickmiss: 'Marker for a missed slider tick in lazer.',
  menuclick: 'Plays while highlighting difficulties in Song Select.',
  'select-expand': 'Plays on opening a beatmap, dropdown, or other expandable menu.',
  'select-difficulty': 'Confirms a highlighted difficulty.',
  spinnerspin: 'Looped spinning sample. Some skins allow the client to vary the pitch.',
  applause: 'Result screen sample after completing a play.',
  'pause-loop': 'Looped sample while the pause menu is open.',
};
const fallbacks: Record<string, string> = {
  'ranking-retry': 'pause-retry',
  'ranking-replay': 'pause-replay',
  sliderstartcircle: 'hitcircle',
  sliderstartcircleoverlay: 'hitcircleoverlay',
  sliderendcircle: 'hitcircle',
  sliderendcircleoverlay: 'hitcircleoverlay',
  'scorebar-marker': 'scorebar-ki',
  'comboburst-fruits': 'comboburst',
  'comboburst-mania': 'comboburst',
  'taiko-normal-hitnormal': 'normal-hitnormal',
  'taiko-normal-hitclap': 'normal-hitclap',
  'taiko-normal-hitfinish': 'normal-hitfinish',
  'taiko-normal-hitwhistle': 'normal-hitwhistle',
  'taiko-soft-hitnormal': 'soft-hitnormal',
  'taiko-soft-hitclap': 'soft-hitclap',
  'taiko-soft-hitfinish': 'soft-hitfinish',
  'taiko-soft-hitwhistle': 'soft-hitwhistle',
};
const nativeOnly = new Set([
  'sliderendmiss',
  'slidertickmiss',
  'fountain-shoot',
  'rank-up',
  'rank-down',
  'spinnerbonus-max',
  'applause-s',
  'applause-a',
  'applause-b',
  'applause-c',
  'applause-d',
]);

function title(id: string) {
  return names[id] ?? id.replace(/[-_]/g, ' ').replace(/^./u, (letter) => letter.toUpperCase());
}
function asset(
  id: string,
  group: string,
  kind: 'image' | 'sound',
  modes: number[],
  source: string,
  scene?: Scene,
): Entry {
  const label = title(id);
  return {
    id,
    label,
    group,
    kind,
    modes,
    scene,
    source,
    description:
      descriptions[id] ??
      (kind === 'image'
        ? `${label} artwork used in ${group.toLowerCase()}.`
        : `${label} sample used in ${group.toLowerCase()}.`),
    fallback: fallbacks[id],
    client: nativeOnly.has(id) ? 'lazer' : undefined,
  };
}

function buildArt() {
  const entries = new Map<string, Entry>();
  for (const [group, mode, ids, scene] of artGroups) {
    for (const filename of ids.split(' ')) {
      const id = filename.toLowerCase();
      const found = entries.get(id);
      const modes = mode === undefined ? [] : [mode];
      const source = reference + (mode === undefined ? 'Interface' : modeSources[mode]);
      if (found && mode !== undefined && found.modes.length) found.modes.push(mode);
      else entries.set(id, asset(id, group, 'image', modes, source, scene));
    }
  }
  return Array.from(entries.values());
}

const soundGroups: [string, string, Scene?, number[]?][] = [
  [
    'Main menu audio',
    'heartbeat welcome seeya menu-back-click menu-direct-click menu-edit-click menu-exit-click menu-freeplay-click menu-multiplayer-click menu-options-click menu-play-click menu-back-hover menu-direct-hover menu-edit-hover menu-exit-hover menu-freeplay-hover menu-multiplayer-hover menu-options-hover menu-play-hover',
    'menu',
  ],
  [
    'Interface audio',
    'key-confirm key-delete key-movement key-press back-button-click back-button-hover check-on check-off click-close click-short-confirm click-short menuback menuhit shutter sliderbar whoosh',
  ],
  ['Song selection audio', 'select-expand select-difficulty menuclick', 'song-select'],
  [
    'Multiplayer audio',
    'match-confirm match-join match-leave match-notready match-ready match-start',
  ],
  [
    'Gameplay audio',
    'metronomelow count count1s count2s count3s gos readys comboburst combobreak failsound sectionpass sectionfail fountain-shoot rank-up rank-down pause-loop pause-back-click pause-continue-click pause-retry-click pause-hover pause-back-hover pause-continue-hover pause-retry-hover',
    'gameplay',
  ],
  ['Result audio', 'applause applause-s applause-a applause-b applause-c applause-d', 'results'],
  ['Spinner samples', 'spinnerspin spinnerbonus spinnerbonus-max', 'gameplay', [0]],
  ['Nightcore samples', 'nightcore-kick nightcore-clap nightcore-hat nightcore-finish', 'gameplay'],
];
for (const set of ['drum', 'normal', 'soft']) {
  const taps = ['hitnormal', 'hitclap', 'hitfinish', 'hitwhistle'];
  const samples = [...taps, 'slidertick', 'sliderslide', 'sliderwhistle'];
  soundGroups.push([
    `${title(set)} sample set`,
    samples.map((s) => `${set}-${s}`).join(' '),
    'gameplay',
  ]);
  soundGroups.push([
    `Taiko ${set} sample set`,
    taps.map((s) => `taiko-${set}-${s}`).join(' '),
    'gameplay',
    [1],
  ]);
}

export const artwork = buildArt();
export const sounds = soundGroups.flatMap(([group, ids, scene, modes]) =>
  ids.split(' ').map((id) => asset(id, group, 'sound', modes ?? [], reference + 'Sounds', scene)),
);

const numberedSprites = new Set(
  `
  play-skip menu-back hit0 hit50 hit100 hit100k hit300 hit300g hit300k
  scorebar-colour ranking-accuracy ranking-maxcombo ranking-perfect
  comboburst comboburst-fruits comboburst-mania followpoint sliderfollowcircle
  taiko-hit0 taiko-hit100 taiko-hit100k taiko-hit300 taiko-hit300k taiko-hit300g
  taikobigcircleoverlay taikohitcircleoverlay taiko-flower-group
  fruit-catcher-idle fruit-catcher-fail fruit-catcher-kiai fruit-ryuuta fruit-orange fruit-orange-overlay fruit-drop
  mania-hit0 mania-hit50 mania-hit100 mania-hit200 mania-hit300 mania-hit300g
  mania-note1 mania-note2 mania-notes mania-note1h mania-note2h mania-notesh
  mania-note1l mania-note2l mania-notesl mania-note1t mania-note2t mania-notest
  mania-stage-bottom mania-stage-light lightingl lightingn sliderendmiss slidertickmiss
`
    .trim()
    .split(/\s+/),
);
const spriteSequences = /^(sliderb|pippidon(?:clear|fail|idle|kiai))(\d+)$/u;
const hitSamples =
  /^(?:taiko-)?(?:normal|soft|drum)-(?:hitnormal|hitclap|hitfinish|hitwhistle|slidertick|sliderslide|sliderwhistle)$/u;
export const imageSuffix = /\.(?:png|jpe?g|webp)$/iu;
export const audioSuffix = /\.(?:wav|mp3|ogg)$/iu;
const assetSuffix = /\.(?:png|jpe?g|webp|wav|mp3|ogg)$/iu;

/** Numbered artwork frames use zero-based indexes. Key, judgement, and glyph numbers are separate assets. */
export function animationFrame(filename: string): { group: string; index: number } | undefined {
  const lower = filename.toLowerCase();
  if (!imageSuffix.test(lower)) return;
  const stem = lower.replace(imageSuffix, '').replace(/@2x$/u, '');
  const separator = stem.lastIndexOf('/') + 1;
  const prefix = stem.slice(0, separator);
  const name = stem.slice(separator);
  const match = /^(.*)-(\d+)$/u.exec(name);
  if (match && numberedSprites.has(match[1]!))
    return { group: prefix + match[1], index: Number(match[2]) };
  const joined = spriteSequences.exec(name);
  if (joined) return { group: prefix + joined[1], index: Number(joined[2]) };
}

/** Gets a stable key for one sprite, its animation and density variants, or one sample family. */
export function family(filename: string): string {
  const lower = filename.replaceAll('\\', '/').toLowerCase();
  const frame = animationFrame(lower);
  if (frame) return frame.group;
  const stem = lower.replace(assetSuffix, '').replace(/@2x$/u, '');
  const separator = stem.lastIndexOf('/') + 1;
  const prefix = stem.slice(0, separator);
  const name = stem.slice(separator);
  if (/^selection-(?:mode|mods|random|options)-over$/u.test(name))
    return prefix + name.slice(0, -5);
  if (imageSuffix.test(lower)) return stem;
  const sequence = /^(key-press|comboburst)-\d+$/u.exec(name);
  if (sequence) return prefix + sequence[1];
  const alternateSample = /^(.*?)(\d+)$/u.exec(name);
  if (alternateSample && hitSamples.test(alternateSample[1]!)) return prefix + alternateSample[1];
  return stem;
}
