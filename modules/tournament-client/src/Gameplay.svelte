<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    Badge,
    Button,
    Checkbox,
    Field,
    Icon,
    LabelValue,
    Layout,
    MediaControl,
    Note,
    Panel,
    PreviewFrame,
    Select,
  } from '@osu-toolbox/ui';
  import { available, sound, pickWindow } from './capture';
  import BrowserSource from './BrowserSource.svelte';
  import Direct from './Direct.svelte';
  import { combined } from './spectate';
  import SceneTools from './SceneTools.svelte';
  import LayoutFiles from './LayoutFiles.svelte';
  import type { LayoutFile } from './layout-file';
  import Artwork from './Artwork.svelte';
  import type { LobbyMedia } from './lobby-media';
  import { score } from './match';
  import {
    allowsLayer,
    canPresent,
    blankStudio,
    groupNames,
    motions,
    sample,
    sampleLibrary,
    copyStudio,
    readyStudio,
    makeBook,
    template,
    cloneBoxes,
    extras,
    visible,
    cloneBranding,
    colorsFor,
    type Screen,
    bounded,
    shift,
    choices,
    names as namesForBox,
    type Studio,
    type Box,
  } from './studio';
  import { saveProfile, loadProfile, type Profile } from './profiles';
  import { listen, type Telemetry } from './telemetry';
  import { draw, palette, playerKey, localBox, tileBoxes, type Slot } from './stage';
  import { beginFade, paintFade, type Fade } from './scenery';
  import type { Board, Pair, Side } from './match';
  import type { connect } from './link';

  let {
    board,
    viewer,
    lobbyMedia,
    link,
    connected,
    openOutput,
    session,
    remember,
    initialPool,
  }: {
    lobbyMedia?: LobbyMedia;
    initialPool: Studio['pool'];
    board: Board;
    viewer: import('@osu-toolbox/module-replay-viewer/spectator').Viewer;
    session?: Profile & { expectedRoom: number; flip: boolean };
    remember: (p: Profile & { expectedRoom: number; flip: boolean }) => void;
    link?: ReturnType<typeof connect>;
    connected: boolean;
    openOutput?: () => Promise<void>;
  } = $props();

  function slot(name = ''): Slot {
    return { id: crypto.randomUUID(), name };
  }
  function slots(roster: Pair<string[]>): Pair<Slot[]> {
    return [roster[0].map(slot), roster[1].map(slot)];
  }
  let obs = $state<BrowserSource>();
  let browserActive = $state(false);
  let direct = $state<Direct>();
  let sessionKey = $state(0);
  let expanded = $state(false);
  let active = $state(false);
  let live = $state(false);
  let observer = $state(slot());
  let players = $state(untrack(() => slots(session?.roster ?? [[''], ['']])));
  let mode = $state('observer');
  let resolution = $state('1080');
  let transitionMs = $state('0');
  let previewFade = $state.raw<Fade>();
  let rate = $state(0);
  let size = $state(untrack(() => session?.count ?? '1'));
  let audio = $state('');
  let requestAudio = $state(false);
  let revision = $state(0);
  let message = $state('');
  let busy = $state('');
  let pending: AbortController | undefined;
  let canvas = $state<HTMLCanvasElement>();
  let controls = $state<HTMLElement>();
  let collapseButton = $state<HTMLButtonElement | null>(null);
  let outputButton = $state<HTMLButtonElement | null>(null);
  let takeButton = $state<HTMLButtonElement | null>(null);
  const pickerId = $props.id();
  const supported = typeof navigator.mediaDevices?.getDisplayMedia === 'function';
  const watching = $derived(mode === 'direct');
  const single = $derived(mode === 'observer');
  const visibleSlots = $derived(single ? [observer] : players.flat());
  const names = $derived.by(() => {
    const map = new Map([[observer.id, 'Spectator']]);
    for (const team of board.teams) {
      players[team.id].forEach((entry, i) => map.set(entry.id, team.name + ' ' + (i + 1)));
    }
    return map;
  });
  const ready = $derived.by(() => {
    void revision;
    return visibleSlots.filter((entry) => available(entry.feed) || entry.play);
  });
  const assigned = $derived(visibleSlots.filter((entry) => entry.feed || entry.stream).length);
  const audioOptions = $derived([
    { value: '', label: 'Muted' },
    ...ready
      .filter((entry) => sound(entry.feed))
      .map((entry) => ({
        value: entry.id,
        label:
          names.get(entry.id) + (entry.name.trim() ? ' · ' + entry.name.trim().slice(0, 40) : ''),
      })),
  ]);

  const sizes = Array.from({ length: 8 }, (_, i) => ({
    value: String(i + 1),
    label: i + 1 + 'v' + (i + 1),
  }));
  const modes = [
    { label: 'Spectator window', value: 'observer' },
    { label: 'Player windows', value: 'players' },
    { label: 'Experimental player links', value: 'direct' },
  ];
  let studio = $state(untrack(() => session?.studio ?? { ...blankStudio(), pool: initialPool }));
  export function poolCards() {
    return studio.pool;
  }
  let library = $state(untrack(() => session?.library ?? sampleLibrary()));
  let group = $state(untrack(() => session?.group ?? groupNames[0]!));
  let layouts = $derived(library[group]![size]!);
  const styles = $state<Record<string, string>>(untrack(() => session?.styles ?? {}));
  let book = $state(untrack(() => session?.book ?? makeBook()));
  let screen = $derived(book.screens.find((s) => s.id === book.selected)!);
  let brand = $derived(screen.branding ?? studio);
  const sceneOptions = $derived(book.screens.map((s) => ({ value: s.id, label: s.name })));
  function ensureLayouts() {
    for (const item of book.screens) layouts[item.id] ??= template(item, group, size);
  }
  untrack(ensureLayouts);
  function initialLayer() {
    ensureLayouts();
    layer = screen.kind === 'Title' ? 'headline' : 'header';
  }
  function createScene(name: string, duplicate: boolean) {
    const id = 'custom-' + crypto.randomUUID();
    const fresh: Screen = duplicate
      ? {
          ...screen,
          id,
          name,
          branding: screen.branding && cloneBranding(screen.branding),
          tint: {
            0: screen.tint?.[0] && { ...screen.tint[0] },
            1: screen.tint?.[1] && { ...screen.tint[1] },
          },
        }
      : { id, name, kind: 'Title', headline: name, subtitle: '' };
    if (duplicate) {
      for (const sizes of Object.values(library))
        for (const layout of Object.values(sizes)) {
          const origin = layout[book.selected];
          if (origin) layout[id] = cloneBoxes(origin);
        }
    }
    book.screens.push(fresh);
    changeScene(id);
    message = name + ' added to preview.';
  }
  function addLayout(file: LayoutFile) {
    if (blockImport || file.counts?.some((n, i) => n !== players[i]!.length)) return;
    const id = 'custom-' + crypto.randomUUID();
    const label = 'Imported ' + file.kind;
    let name = label,
      index = 1;
    while (book.screens.some((s) => s.name.toLowerCase() === name.toLowerCase()))
      name = label + ' ' + ++index;
    const boxes = cloneBoxes(file.boxes);
    if (boxes.chat) boxes.chat.hidden = true;
    const branding = {
      ...cloneBranding(blankStudio()),
      ...file.style,
      showNames: studio.showNames,
      showPP: studio.showPP,
    };
    layouts[id] = boxes;
    book.screens.push({ id, name, kind: file.kind, headline: '', subtitle: '', branding });
    publishChat = false;
    audio = '';
    changeScene(id);
    message = name + ' added to private preview. Save layout to keep it on this device.';
  }
  function deleteScene() {
    const id = book.selected;
    if (!id.startsWith('custom-') || air?.id === id) return;
    changeScene('soon');
    book.screens = book.screens.filter((s) => s.id !== id);
    for (const sizes of Object.values(library))
      for (const layout of Object.values(sizes)) delete layout[id];
    message = 'Scene removed. Starting Soon is in preview.';
  }
  function snapshot(): Profile {
    const roster = players.map((team) => team.map((p) => p.name.trim().slice(0, 40))) as Pair<
      string[]
    >;
    return {
      studio,
      book,
      layouts,
      group,
      count: size,
      library,
      roster,
      styles: { ...styles, [group]: studio.motion },
    };
  }
  function selectGroup(value: string) {
    styles[group] = studio.motion;
    group = value;
    library[group]![size] ??= sample(group, size);
    studio.motion = styles[group] ?? motions[groupNames.indexOf(group)]!;
    publishChat = false;
    initialLayer();
  }
  function countLayout(value: string) {
    library[group]![value] ??= sample(group, value);
    size = value;
    publishChat = false;
    initialLayer();
  }
  onDestroy(() => remember({ ...snapshot(), expectedRoom, flip }));
  let tab = $state('Windows');
  let layer = $state(untrack(() => (screen.kind === 'Title' ? 'headline' : 'header')));
  let snap = $state(true);
  let profileBusy = $state(false);
  let frame = $state.raw<Telemetry | null>(null);
  let artwork = $state<Artwork>();
  export function roomRevision(id: number) {
    if (!disconnect) return;
    return frame?.identified && frame.room === 'Room ' + id ? (frame.revision ?? null) : null;
  }
  export async function stageSong(media: LobbyMedia) {
    if (!expanded) await setup();
    if (media !== lobbyMedia || profileBusy) return;
    tab = 'Song & chat';
    autoSong = false;
    await tick();
    if (media !== lobbyMedia || !artwork) return;
    studio.song = media.title;
    studio.stats = '';
    studio.cover = media.cover;
    artwork.stage(media);
    controls?.focus();
    controls?.scrollIntoView({ block: 'nearest' });
  }
  let disconnect = $state.raw<(() => void) | undefined>();
  const blockImport = $derived(
    !!(assigned || busy || live || disconnect || profileBusy || watching),
  );
  let feedStatus = $state('');
  let manual = $state<Pair<string>>(['', '']);
  let publishChat = $state(false);
  let autoSong = $state(false);
  let flip = $state(untrack(() => session?.flip ?? false));
  let air = $state.raw<{
    view: Studio;
    confirmed?: Board;
    fade?: Fade;
    id: string;
    name: string;
    roster?: Pair<Slot[]>;
    room?: string;
    autoSong: boolean;
    publishChat: boolean;
    flip: boolean;
  }>();
  let hiddenLive = $state<Record<string, boolean>>({});
  let quick = $state(false);
  function toggleLive(id: string) {
    hiddenLive[id] = !hiddenLive[id];
    if (id === 'chat' && hiddenLive.chat) {
      publishChat = false;
      if (air) air = { ...air, publishChat: false, view: { ...air.view, chat: [] } };
    }
    obs?.clear();
    link?.invalidate(id === 'chat' && hiddenLive.chat);
    message =
      (namesForBox[id] ?? id) +
      (hiddenLive[id] ? ' hidden on output across scenes.' : ' restored where enabled.');
  }
  function masked(view: Studio) {
    const layers = { ...view.boxes };
    for (const [id, hide] of Object.entries(hiddenLive)) {
      if (hide && layers[id]) layers[id] = { ...layers[id], hidden: true };
    }
    return layers;
  }
  let hiddenLabels = $derived(
    Object.keys(hiddenLive)
      .filter((k) => hiddenLive[k])
      .map((k) => namesForBox[k]),
  );
  const locked = $derived(live && air?.view.scene === 'Gameplay');
  const editable = $derived(!busy && !locked);
  const output = document.createElement('canvas');
  let options = $derived(
    choices([
      watching ? 'Players' : 'Windows',
      'Teams',
      'Scores',
      'Scenes',
      'Layout',
      'Branding',
      'Gradients',
      'Song & chat',
      'Mappool',
    ]),
  );
  let boxes = $derived(layouts[book.selected]!);
  let editing = $derived(tab === 'Layout');
  const canTake = $derived(canPresent(studio.scene, board));
  let canShow = $derived(
    studio.scene === 'Post-game'
      ? visible(boxes, 'result')
      : studio.scene !== 'Gameplay' || (ready.length > 0 && !boxes.players?.hidden),
  );
  let mapCount = $derived(board.next + '-' + board.teams.reduce((sum, t) => sum + t.points, 0));
  let previous = '';
  $effect(() => {
    const key = mapCount + '-' + board.detail;
    if (previous && previous !== key) {
      manual = ['', ''];
      if (air?.view.scene === 'Gameplay') offAir();
    }
    previous = key;
  });
  function leaveFeed() {
    disconnect?.();
    disconnect = undefined;
    frame = null;
    publishChat = false;
    autoSong = false;
    feedStatus = '';
    if (air?.room !== undefined) offAir();
  }

  let expectedRoom = $state(untrack(() => session?.expectedRoom ?? 0));
  export async function lineup(roster: Pair<string[]>, roomId: number) {
    if (assigned || busy || live || disconnect || profileBusy || (watching && active)) return false;
    expectedRoom = roomId;
    flip = board.teams[0]!.id === 1;
    const sides: Pair<string[]> = [
      roster[0].length ? roster[0] : [''],
      roster[1].length ? roster[1] : [''],
    ];
    if (flip) sides.reverse();
    players = slots(sides);
    countLayout(
      sides[0].length === sides[1].length && sides[0].length <= 8
        ? String(sides[0].length)
        : 'custom',
    );
    mode = 'observer';
    tab = 'Windows';
    if (!expanded) await setup();
    await tick();
    controls?.focus({ preventScroll: true });
    controls?.scrollIntoView({ block: 'nearest' });
    return true;
  }
  function startFeed() {
    leaveFeed();
    message = '';
    disconnect = listen((next, status, closed) => {
      if (expectedRoom && next?.identified && next.room !== 'Room ' + expectedRoom) {
        leaveFeed();
        message =
          'tosu is showing another room. Check room ' + expectedRoom + ' before reconnecting.';
        return;
      }
      if (air?.room !== undefined && (!next || air.room !== next.room)) offAir();
      if (!next?.identified || next.room !== frame?.room) publishChat = false;
      frame = next;
      feedStatus = status;
      if (closed) {
        disconnect = undefined;
        message = status + ' Check the game and reconnect under Scores.';
      }
    });
  }
  function mapped(f: Telemetry | null, reverse: boolean): Telemetry | undefined {
    if (!f) return;
    if (!reverse) return f;
    return {
      ...f,
      totals: f.totals ? [f.totals[1], f.totals[0]] : null,
      players: [f.players[1], f.players[0]],
    };
  }
  let totals = $derived<Pair<number> | null>(
    manual.every(score) ? [Number(manual[0]), Number(manual[1])] : null,
  );
  let draft = $derived({
    ...studio,
    ...brand,
    song: studio.song || (watching ? (direct?.song() ?? '') : ''),
    headline: screen.headline,
    subtitle: screen.subtitle,
    gradients: colorsFor(screen, brand),
    totals: disconnect ? null : totals,
    boxes,
  });
  let directTotals = $state.raw<Pair<number> | null>(null);
  let preview = $derived.by(() => {
    const view = readyStudio(draft, boxes, mapped(frame, flip), publishChat, autoSong);
    if (watching && view.scene === 'Gameplay') view.totals = directTotals;
    return view;
  });
  let composition = $derived({
    board,
    observer: single ? observer : undefined,
    players,
    studio: preview,
  });
  let tiles = $derived(
    allowsLayer(studio.scene, 'players') &&
      (!single || studio.scene === 'Lobby') &&
      boxes.players &&
      !boxes.players.hidden
      ? tileBoxes(composition)
      : {},
  );
  let tileLabels = $derived.by(() => {
    const map = new Map<string, string>();
    for (const team of board.teams)
      players[team.id].forEach((slot, i) => map.set(playerKey(team.id, i), names.get(slot.id)!));
    return map;
  });
  let layers = $derived([
    ...Object.keys(namesForBox)
      .filter((key) => allowsLayer(studio.scene, key))
      .map((value) => ({ value, label: namesForBox[value]! })),
    ...Object.keys(tiles).map((value) => ({ value, label: tileLabels.get(value) || 'Player' })),
  ]);
  let selected = $derived(layers.find((l) => l.value === layer)?.value || 'header');
  function boxFor(key: string) {
    return tiles[key] ?? boxes[key] ?? (extras[key] && { ...extras[key], hidden: true });
  }
  let selectedBox = $derived(boxFor(selected)!);
  type History = { past: Record<string, Box>[]; future: Record<string, Box>[] };
  let histories = $state<Record<string, History>>({});
  let scope = $derived([group, size, book.selected].join(':'));
  let history = $derived(histories[scope]);
  function saveStep() {
    histories[scope] ??= { past: [], future: [] };
    const h = histories[scope]!;
    h.past.push(cloneBoxes(boxes));
    if (h.past.length > 60) h.past.shift();
    h.future = [];
  }
  function step(back: boolean) {
    if (!history) return;
    const next = (back ? history.past : history.future).pop();
    if (!next) return;
    (back ? history.future : history.past).push(cloneBoxes(boxes));
    layouts[book.selected] = next;
  }
  function center(horizontal: boolean) {
    const box = selectedBox;
    const side = board.teams.findIndex((t) => selected.startsWith('slot-' + t.id + '-'));
    const area = boxes.players;
    const x = side < 0 ? 0.5 : area!.x + (area!.width * (side + 0.5)) / 2;
    const y = side < 0 ? 0.5 : area!.y + area!.height / 2;
    setBox(
      selected,
      horizontal ? { ...box, x: x - box.width / 2 } : { ...box, y: y - box.height / 2 },
    );
  }
  function showLayer(key: string, value: boolean) {
    const b = boxFor(key);
    if (b) setBox(key, { ...b, hidden: !value });
    if (key === 'chat' && !value) publishChat = false;
  }
  let points = $derived(
    editing
      ? layers.flatMap(({ value: id, label: name }) => {
          const box = boxFor(id);
          if (!box || box.hidden) return [];
          return [
            {
              ...box,
              id,
              name,
              movable: !box.locked,
              selected: selected === id,
              handleX: box.locked ? undefined : box.x + box.width,
              handleY: box.locked ? undefined : box.y + box.height,
            },
          ];
        })
      : [],
  );
  function adjust(id: string, dx: number, dy: number): [number, number] {
    const b = boxFor(id);
    if (!b) return [0, 0];
    const next = shift(b, dx, dy, snap);
    return [((next.x - b.x) * 16) / 9, next.y - b.y];
  }
  function setBox(id: string, box: Box) {
    saveStep();
    const side = board.teams.findIndex((t) => id.startsWith('slot-' + t.id + '-'));
    boxes[id] = side >= 0 ? localBox(boxes.players!, side, box) : box;
  }
  function moveLayer(id: string, dx: number, dy: number, keyboard = false, sizing = false) {
    const b = boxFor(id);
    if (b && !b.locked) setBox(id, shift(b, dx, dy, snap && !keyboard, sizing));
  }
  function changeScene(value: string) {
    if (book.selected !== value) {
      publishChat = false;
      previewFade = beginFade(Number(transitionMs));
    }
    book.selected = value;
    studio.scene = screen.kind;
    initialLayer();
  }
  export async function openScene(teams = false) {
    if (!expanded) await setup();
    changeScene(teams ? 'Teams' : 'Mappool');
    tab = teams ? 'Teams' : 'Mappool';
    await tick();
    controls?.focus();
    controls?.scrollIntoView({ block: 'center' });
  }
  async function profile(load: boolean) {
    profileBusy = true;
    try {
      if (load) {
        const saved = await loadProfile();
        if (assigned || busy || live) {
          message = 'Stop capture and show the scoreboard before loading a layout.';
          return;
        }
        leaveFeed();
        expectedRoom = 0;
        flip = false;
        studio = saved.studio;
        library = saved.library;
        book = saved.book;
        histories = {};
        publishChat = false;
        for (const key of Object.keys(styles)) delete styles[key];
        Object.assign(styles, saved.styles);
        group = saved.group;
        size = saved.count;
        players = slots(saved.roster);
        initialLayer();
        message = 'Stream layout loaded in preview.';
      } else {
        await saveProfile(snapshot());
        message = 'Stream layout saved on this device.';
      }
    } catch {
      message = load
        ? 'No readable stream layout found on this device.'
        : 'Could not save the layout. Try smaller pictures or free some space.';
    } finally {
      profileBusy = false;
    }
  }
  function stageScene() {
    const postGame = studio.scene === 'Post-game';
    const roster =
      postGame || studio.scene === 'Gameplay'
        ? undefined
        : (players.map((team) => team.map(({ id, name }) => ({ id, name }))) as Pair<Slot[]>);
    obs?.clear();
    link?.invalidate();
    air = {
      id: screen.id,
      name: screen.name,
      roster,
      view: copyStudio(postGame ? preview : draft),
      confirmed: postGame ? board : undefined,
      fade: air?.id === screen.id ? undefined : beginFade(Number(transitionMs)),
      room: postGame ? undefined : frame?.room,
      autoSong: !postGame && autoSong,
      publishChat: !postGame && publishChat && visible(boxes, 'chat') && !hiddenLive.chat,
      flip,
    };
  }
  async function setup() {
    expanded = !expanded;
    if (!expanded) return;
    active = true;
    await tick();
    controls?.focus({ preventScroll: true });
    controls?.scrollIntoView({ block: 'nearest' });
  }
  function offAir() {
    obs?.clear();
    link?.stopVideo();
    air = undefined;
    live = false;
  }
  export function releaseWindows() {
    if (!watching && (busy || assigned)) end();
  }
  function end() {
    leaveFeed();
    sessionKey++;
    pending?.abort();
    pending = undefined;
    busy = '';
    offAir();
    audio = '';
    for (const entry of [observer, ...players.flat()]) {
      entry.feed?.close();
      entry.feed = undefined;
      entry.stream = entry.play = undefined;
      entry.status = entry.incoming = undefined;
    }
    message = watching
      ? 'Player links closed.'
      : 'Capture stopped. The output shows the scoreboard.';
  }
  onDestroy(end);

  function resize(count: string) {
    countLayout(count);
    if (count === 'custom') return;
    for (const team of players) {
      while (team.length < Number(count)) team.push(slot());
      team.splice(Number(count));
    }
  }
  function remove(id: Side, entry: Slot) {
    entry.feed?.close();
    if (audio === entry.id) audio = '';
    players[id] = players[id].filter((s) => s.id !== entry.id);
    countLayout(
      players[0].length === players[1].length && players[0].length <= 8
        ? String(players[0].length)
        : 'custom',
    );
    void tick().then(() => document.getElementById(pickerId + '-add-' + id)?.focus());
  }
  function detach(entry: Slot) {
    if (audio === entry.id) audio = '';
    entry.feed?.close();
    entry.feed = undefined;
    if (air?.view.scene === 'Gameplay' && !visibleSlots.some((s) => available(s.feed))) offAir();
  }
  async function choose(entry: Slot, trigger: HTMLElement) {
    if (!editable) return;
    busy = entry.id;
    message = '';
    const request = new AbortController();
    pending = request;
    try {
      const next = await pickWindow(requestAudio, request.signal, (ended) => {
        revision++;
        if (ended) {
          detach(entry);
          message =
            names.get(entry.id) +
            (live
              ? ' disconnected. Select Show scoreboard to replace this window.'
              : ' disconnected. Choose a new window.');
        } else if (audio === entry.id && (!sound(entry.feed) || !available(entry.feed))) {
          audio = '';
          message = 'The selected audio source stopped. Output muted.';
        }
      });
      if (request.signal.aborted) {
        next.close();
        return;
      }
      detach(entry);
      entry.feed = next;
      message =
        requestAudio && !sound(next)
          ? 'This window has no shared audio. Use application audio capture in OBS.'
          : 'Check the preview for private content before showing gameplay.';
    } catch (error) {
      if (request.signal.aborted) return;
      message =
        error instanceof DOMException
          ? 'No window shared. Check permissions or choose again.'
          : error instanceof Error
            ? error.message
            : 'Capture failed. Choose another window.';
    } finally {
      if (pending === request) {
        busy = '';
        pending = undefined;
        await tick();
        trigger.focus({ preventScroll: true });
      }
    }
  }
  function take() {
    if ((!connected && !browserActive) || !canShow || busy || !canTake || !canvas) return;
    message = '';
    stageScene();
    if (live) return;
    live = true;
    void tick().then(() => outputButton?.focus());
  }
  $effect(() => {
    if (!link || !connected || !live) return;
    const target = link;
    let since = performance.now(),
      count = 0;
    rate = 0;
    target.startVideo(
      () => {
        if (!browserActive) live = false;
        message = 'Video output disconnected. Check the scoreboard and show gameplay again.';
      },
      () => {
        count++;
        const now = performance.now();
        if (now - since >= 1000) {
          rate = Math.round((1000 * count) / (now - since));
          count = 0;
          since = now;
        }
      },
    );
    return () => target.stopVideo();
  });
  async function showScore() {
    offAir();
    await tick();
    (expanded ? takeButton : collapseButton)?.focus();
  }
  $effect(() => {
    // A corrected score can keep the same winner, map number and series
    // points. Never silently substitute a new board in a confirmed result.
    if (air?.confirmed && air.confirmed !== board) {
      offAir();
      message = 'Scoreboard changed. Review the result before showing it again.';
    } else if ((!connected && !browserActive) || (air && !canPresent(air.view.scene, board)))
      offAir();
  });
  function audible(view: Studio) {
    if (!visible(view.boxes, 'players') || hiddenLive.players) return false;
    if (single) return audio === observer.id;
    return players.some((team, id) =>
      team.some((entry, i) => entry.id === audio && !view.boxes[playerKey(id as Side, i)]?.hidden),
    );
  }
  $effect(() => {
    const source =
      live &&
      air?.view.scene === 'Gameplay' &&
      audible(air.view) &&
      ready.find((entry) => entry.id === audio);
    const track = source && sound(source.feed);
    if (!track) return;
    const player = new Audio();
    player.srcObject = new MediaStream([track]);
    void player.play().catch(() => {
      if (player.srcObject) {
        message = 'Audio playback failed. Choose a different source.';
        audio = '';
      }
    });
    return () => {
      player.pause();
      player.srcObject = null;
    };
  });

  $effect(() => {
    const surface = canvas;
    if (!surface || !active) return;
    const ctx = surface.getContext('2d', { alpha: false });
    if (!ctx) return;
    const colors = palette();
    // A smaller private monitor avoids a second full 1080p composite on the operator display.
    surface.width = 960;
    surface.height = 540;
    output.height = browserActive ? 1080 : Number(resolution);
    output.width = (output.height * 16) / 9;
    const program = output.getContext('2d', { alpha: false });
    if (!program) return;
    function paint() {
      direct?.paint();
      if (watching) {
        const next = combined(players);
        if (next?.[0] !== directTotals?.[0] || next?.[1] !== directTotals?.[1]) directTotals = next;
      }
      const shot = air;
      if (live && shot) {
        const view = shot.view;
        const data = shot.room === undefined ? undefined : mapped(frame, shot.flip);
        const studio = readyStudio(view, masked(view), data, shot.publishChat, shot.autoSong);
        if (watching && view.scene === 'Gameplay') studio.totals = combined(players);
        draw(
          program!,
          {
            board: shot.confirmed ?? board,
            players: shot.roster ?? players,
            observer: single ? observer : undefined,
            studio,
          },
          colors,
        );
        if (shot.fade) paintFade(program!, colors.base, shot.fade);
        if (browserActive) void obs?.picture(output);
        if (connected) void link?.picture(output, view.scene, studio.boxes.chat);
      }
      if (expanded) {
        draw(ctx!, composition, colors);
        if (previewFade && !paintFade(ctx!, colors.base, previewFade)) previewFade = undefined;
      }
    }
    if (!expanded && !live && !(watching && assigned)) return;
    untrack(paint);
    const timer = setInterval(
      paint,
      live ||
        (expanded && previewFade) ||
        assigned ||
        brand.motion !== 'Still' ||
        draft.gradients.some((g) => g.enabled && g.animate)
        ? 1000 / 30
        : 100,
    );
    return () => clearInterval(timer);
  });
</script>

{#snippet picker(entry: Slot)}
  {@const label = names.get(entry.id)}
  <Layout kind="stackable-field-action">
    {#if !single}
      <Field
        compact
        label={label + ' name'}
        placeholder={label}
        bind:value={entry.name}
        disabled={locked}
      />
    {:else}
      <LabelValue>{entry.feed ? 'Spectator window selected' : 'No window selected'}</LabelValue>
    {/if}
    <Layout kind="row">
      <Button
        size="sm"
        variant="outline"
        id={pickerId + entry.id}
        aria-label={(entry.feed ? 'Replace ' : 'Choose ') + label + ' window'}
        disabled={!editable || !supported}
        onclick={(event) => choose(entry, event.currentTarget)}
      >
        <Icon name="Monitor" />{busy === entry.id
          ? 'Choosing…'
          : entry.feed
            ? 'Replace'
            : 'Choose window'}
      </Button>
      {#if entry.feed}
        <Button
          size="sm"
          variant="ghost"
          disabled={!editable}
          aria-label={'Stop sharing ' + label}
          onclick={async () => {
            detach(entry);
            await tick();
            document.getElementById(pickerId + entry.id)?.focus();
          }}
        >
          Stop
        </Button>
      {/if}
    </Layout>
  </Layout>
{/snippet}

<Panel title="Gameplay" icon="Monitor" compact>
  {#snippet action()}
    <Layout kind="row">
      {#if active}
        <Badge variant={live ? 'success' : 'secondary'}>
          {live ? 'On air' : 'Private preview'}
        </Badge>
        {#if studio.scene === 'Gameplay' || assigned || busy}<Note live>
            {ready.length} of {visibleSlots.length} ready
          </Note>{/if}
        {#if live && air}<Badge variant="secondary">{air.name}</Badge>{/if}
        {#if disconnect}<Note>tosu · {frame ? 'Receiving' : 'Waiting'}</Note>{/if}
        {#if live && rate}<Note>{rate} fps · {browserActive ? '1080' : resolution}p</Note>{/if}
      {/if}
      {#if live}
        <Button
          variant={hiddenLive.chat ? 'secondary' : 'outline'}
          onclick={() => toggleLive('chat')}
        >
          {hiddenLive.chat ? 'Restore chat' : 'Hide chat now'}
        </Button>
        <Button variant="outline" aria-expanded={quick} onclick={() => (quick = !quick)}>
          On-air layers
        </Button>
        <Button bind:ref={outputButton} onclick={showScore}>
          {browserActive
            ? connected
              ? 'Show scoreboard and clear OBS'
              : 'Clear OBS'
            : 'Show scoreboard'}
        </Button>
      {/if}

      {#if assigned || busy}
        <Button
          variant="outline"
          onclick={() => {
            end();
            collapseButton?.focus();
          }}
        >
          {watching ? 'Disconnect players' : 'Stop capture'}
        </Button>
      {/if}
      <Button
        bind:ref={collapseButton}
        variant="secondary"
        aria-expanded={expanded}
        onclick={setup}
      >
        {expanded ? 'Collapse' : active ? 'Show controls' : 'Set up capture'}
      </Button>
    </Layout>
  {/snippet}
  <BrowserSource bind:this={obs} bind:enabled={browserActive} />
  {#if !active}
    <Note>
      Choose the official spectator window or assign individual osu!tourney windows. Players need no
      extra software.
    </Note>
  {:else}
    {#if live && air && quick}
      <Layout kind="row">
        <LabelValue>On air · {air.name}</LabelValue>
        {#each Object.keys(namesForBox).filter((k) => k !== 'chat' && (hiddenLive[k] || visible(air!.view.boxes, k))) as key (key)}
          <Button variant="outline" size="sm" onclick={() => toggleLive(key)}>
            {hiddenLive[key] ? 'Restore' : 'Hide'}
            {namesForBox[key]}
          </Button>
        {/each}
      </Layout>
      <Note>
        Changes here are immediate and follow every scene. Hiding the player grid also mutes its
        audio.
      </Note>
    {/if}
    {#if hiddenLabels.length}<Note live>Hidden on output · {hiddenLabels.join(' · ')}</Note>{/if}
    {#if message}<Note live>{message}</Note>{/if}
    <div hidden={!expanded}>
      <section aria-label="Capture setup" tabindex="-1" bind:this={controls}>
        <Layout kind="stack">
          <Layout kind="between">
            <Layout kind="row">
              <Select
                label="Layout group"
                options={groupNames.map((value, i) => ({
                  value,
                  label:
                    value +
                    ' · ' +
                    (screen.branding?.motion ??
                      (group === value ? studio.motion : (styles[value] ?? motions[i]))),
                }))}
                bind:value={() => group, selectGroup}
              />
              <Select
                label="Players per side"
                options={[...sizes, { value: 'custom', label: 'Custom' }]}
                bind:value={() => size, resize}
                disabled={!editable || !!assigned}
              />
              <Select
                label="Scene"
                options={sceneOptions}
                bind:value={() => book.selected, changeScene}
              />
              <Button size="sm" variant="outline" onclick={() => (tab = 'Scenes')}>
                Manage scenes
              </Button>
              <Button
                variant={editing ? 'secondary' : 'outline'}
                size="sm"
                onclick={() => (tab = editing ? (watching ? 'Players' : 'Windows') : 'Layout')}
              >
                {editing ? 'Finish layout' : 'Edit layout'}
              </Button>
            </Layout>
            <Layout kind="row">
              <Button
                size="sm"
                variant="outline"
                disabled={profileBusy}
                onclick={() => profile(false)}
              >
                Save layout
              </Button>
              <Button
                size="sm"
                variant="outline"
                disabled={profileBusy || !!assigned || !!busy || live}
                onclick={() => profile(true)}
              >
                Load layout
              </Button>
              <LayoutFiles
                view={draft}
                {scope}
                {group}
                counts={[players[0].length, players[1].length]}
                blocked={blockImport}
                add={addLayout}
              />
            </Layout>
          </Layout>
          <Layout kind="inspector">
            <Layout kind="stack">
              <PreviewFrame
                label="Gameplay preview"
                bind:canvas
                grid={editing && snap}
                {points}
                {adjust}
                select={(id) => (layer = id)}
                move={moveLayer}
                resize={(id, x, y, k) => moveLayer(id, x, y, k, true)}
              />
              {#if studio.scene === 'Post-game'}
                <Note live>
                  {#if !canTake}
                    Record a map result to prepare the post-game scene.
                  {:else if !canShow}
                    Enable Map result in Manage scenes before showing this scene.
                  {:else}
                    {board.detail} · {board.teams.map((t) => t.name + ' ' + t.total).join(' · ')} · Series
                    {board.teams.map((t) => t.points).join(' – ')}
                  {/if}
                </Note>
              {:else if preview.totals}
                <Note>
                  {board.teams
                    .map((t) => t.name + ' ' + preview.totals![t.id].toLocaleString('en-US'))
                    .join(' · ')} · {preview.totals[0] === preview.totals[1]
                    ? 'Tied'
                    : board.teams.find(
                        (t) => t.id === (preview.totals![0] > preview.totals![1] ? 0 : 1),
                      )?.name +
                      ' +' +
                      Math.abs(preview.totals[0] - preview.totals[1]).toLocaleString('en-US')}
                </Note>
              {/if}
              <Layout kind="between">
                <Layout kind="row">
                  <Badge variant={connected ? 'success' : 'secondary'}>
                    {connected ? 'Scoreboard connected' : 'Scoreboard closed'}
                  </Badge>
                  <Note>
                    {live
                      ? 'Edits stay private until you update the output.'
                      : 'Only you can see this preview.'}
                  </Note>
                </Layout>
                {#if !connected}
                  <Button variant="outline" onclick={openOutput} disabled={!openOutput}>
                    {browserActive ? 'Open scoreboard window' : 'Open output'}
                  </Button>
                {/if}
                {#if connected || browserActive}
                  <Button
                    bind:ref={takeButton}
                    onclick={take}
                    disabled={!canShow ||
                      !!busy ||
                      !canTake ||
                      typeof createImageBitmap !== 'function'}
                  >
                    {live ? 'Update output' : 'Show ' + screen.name.toLowerCase()}
                  </Button>
                {/if}
              </Layout>
              <Layout kind="grid">
                <Select
                  label="Output resolution"
                  options={[
                    { value: '1080', label: '1080p · Full HD' },
                    { value: '720', label: '720p · Lower load' },
                  ]}
                  disabled={browserActive}
                  bind:value={() => (browserActive ? '1080' : resolution), (v) => (resolution = v)}
                />
                <Select
                  label="Scene transition"
                  options={[
                    { value: '0', label: 'Cut' },
                    { value: '250', label: 'Fade in · 250 ms' },
                    { value: '500', label: 'Fade in · 500 ms' },
                  ]}
                  bind:value={transitionMs}
                />
              </Layout>
              {#if !supported && !watching}
                <p role="alert">
                  Window capture is unavailable. Open the desktop app on a supported system.
                </p>
              {:else if board.phase !== 'Live' && studio.scene !== 'Post-game'}
                <Note>
                  Use Post-game after recording a result, or show a title scene during breaks and
                  after the final result.
                </Note>
              {:else if ready.length && ready.length !== visibleSlots.length}
                <Note>Missing players appear as waiting tiles in the broadcast.</Note>
              {/if}
            </Layout>
            <Layout kind="stack">
              <Select label="Controls" {options} bind:value={tab} />
              <Layout kind="scroll">
                {#if expectedRoom && tab === 'Windows'}<Note>
                    Room {expectedRoom} · Select the official spectator in the system picker. Confirm
                    the lineup under Teams before going live.
                  </Note>{/if}
                {#if tab === 'Players' || tab === 'Windows'}
                  <Select
                    label="Source"
                    options={modes}
                    bind:value={
                      () => mode,
                      (v) => {
                        mode = v;
                        tab = v === 'direct' ? 'Players' : 'Windows';
                      }
                    }
                    disabled={!editable || !!assigned}
                  />
                {/if}
                {#if watching}
                  <div hidden={tab !== 'Players'}>
                    {#key sessionKey}
                      <Direct bind:this={direct} slots={visibleSlots} {names} {viewer} {locked} />
                    {/key}
                  </div>
                {/if}
                {#if editing}
                  <Select
                    label="Layer"
                    options={layers}
                    bind:value={() => selected, (v) => (layer = v)}
                  />
                  <Layout kind="row">
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={!history?.past.length}
                      onclick={() => step(true)}
                    >
                      Undo layout
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={!history?.future.length}
                      onclick={() => step(false)}
                    >
                      Redo layout
                    </Button>
                  </Layout>
                  <Layout kind="row">
                    <Checkbox
                      label="Show layer"
                      bind:checked={() => !selectedBox.hidden, (v) => showLayer(selected, v)}
                    />
                    <Checkbox
                      label="Lock position"
                      bind:checked={
                        () => !!selectedBox.locked,
                        (v) => setBox(selected, { ...selectedBox, locked: v })
                      }
                    />
                    <Checkbox label="Snap to grid" bind:checked={snap} />
                  </Layout>
                  {#if !selectedBox.locked}
                    <Layout kind="row">
                      <Button size="sm" variant="outline" onclick={() => center(true)}>
                        Center horizontally
                      </Button>
                      <Button size="sm" variant="outline" onclick={() => center(false)}>
                        Center vertically
                      </Button>
                    </Layout>
                    <Note>
                      Drag a layer or its corner. Use arrow keys for fine moves and Shift for larger
                      steps.
                    </Note>
                    {#each ['x', 'y', 'width', 'height'] as prop (prop)}
                      {@const key = prop as 'x' | 'y' | 'width' | 'height'}
                      <MediaControl
                        label={prop === 'x'
                          ? 'Left'
                          : prop === 'y'
                            ? 'Top'
                            : prop === 'width'
                              ? 'Width'
                              : 'Height'}
                        step={0.001}
                        bind:value={
                          () => selectedBox[key],
                          (v) => setBox(selected, bounded({ ...selectedBox, [key]: Number(v) }))
                        }
                      />
                    {/each}
                  {:else}<Note>Unlock the layer to move or resize it.</Note>{/if}
                  <Layout kind="row">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={!!selectedBox.locked}
                      onclick={() => {
                        if (selected === 'chat') publishChat = false;
                        saveStep();
                        const value = template(screen, group, size)[selected];
                        if (value) boxes[selected] = value;
                        else delete boxes[selected];
                      }}
                    >
                      Reset layer
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() => {
                        saveStep();
                        layouts[book.selected] = template(screen, group, size);
                        publishChat = false;
                        initialLayer();
                      }}
                    >
                      Reset scene
                    </Button>
                  </Layout>
                {:else if tab === 'Teams'}
                  <Note>
                    Set the lineup for each side. Use {watching ? 'Players' : 'Windows'} to match players
                    to sources. Save layout includes the names you enter here.
                  </Note>
                  {#each board.teams as team (team.id)}
                    <LabelValue>{team.name}</LabelValue>
                    <Field
                      label={team.name + ' seed (optional)'}
                      bind:value={studio.seeds[team.id]}
                      clearable
                    />
                    {#each players[team.id] as entry (entry.id)}
                      <Field
                        label={names.get(entry.id) + ' name'}
                        placeholder={names.get(entry.id)}
                        bind:value={entry.name}
                        disabled={locked}
                        clearable
                      />
                    {/each}
                  {/each}
                {:else if tab === 'Scores'}
                  {#if disconnect}
                    <Button variant="outline" onclick={leaveFeed}>Disconnect tosu</Button>
                    <Checkbox label="Reverse feed teams" bind:checked={flip} />
                    {#if frame}
                      <Note>
                        {board.teams.find((t) => t.id === (flip ? 1 : 0))?.name} receives the left feed.
                        Check player names and match before taking the scene.
                      </Note>
                      {#each board.teams as team (team.id)}
                        <LabelValue>
                          {team.name} · {preview.totals?.[team.id]?.toLocaleString('en-US') ?? '—'}
                        </LabelValue>
                        {#each preview.data?.players[team.id] ?? [] as player, i (i)}
                          <Note>
                            {player.name || 'Waiting'} · {player.score ?? '—'} · {player.pp?.toFixed(
                              1,
                            ) ?? '—'} pp
                          </Note>
                        {/each}
                      {/each}
                      <Checkbox label="Use feed song" bind:checked={autoSong} />
                      <Checkbox
                        label="Share live chat in this scene"
                        disabled={!frame.identified || !visible(boxes, 'chat') || !!hiddenLive.chat}
                        bind:checked={
                          () => publishChat,
                          (v) => {
                            publishChat = v;
                            if (!v && air?.id === screen.id && air.publishChat) toggleLive('chat');
                          }
                        }
                      />
                      {#if !frame.identified}<Note>
                          Auto-sharing needs a room ID. Add individual messages below instead.
                        </Note>{/if}
                      <Note>
                        Enable Lobby chat in Manage scenes first. Taking this scene with live chat
                        on shares future messages from this room. Switching previews clears the next
                        take’s permission.
                      </Note>
                      {#each frame.chat as line, i (i)}
                        <Layout kind="stackable-field-action">
                          <Note>{line}</Note>
                          {#if !publishChat}<Button
                              size="sm"
                              variant="ghost"
                              aria-label={'Add chat line ' + (i + 1) + ' to preview'}
                              onclick={() => (studio.chat = [...studio.chat.slice(-4), line])}
                            >
                              Add line
                            </Button>{/if}
                        </Layout>
                      {/each}
                    {/if}
                  {:else}
                    <Button variant="outline" onclick={startFeed}>Connect tosu</Button>
                    <Note>
                      Optional local feed for stable osu!tourney or lazer multiplayer spectating. No
                      game commands are sent.
                    </Note>
                    {#each board.teams as team (team.id)}
                      <Field
                        label={team.name + ' broadcast score'}
                        bind:value={manual[team.id]}
                        error={manual[team.id] && !score(manual[team.id])
                          ? 'Use 1–12 digits.'
                          : undefined}
                      />
                    {/each}
                    <Button size="sm" variant="ghost" onclick={() => (manual = ['', ''])}>
                      Clear broadcast scores
                    </Button>
                    <Note>
                      Use combined totals. Changes stay in preview until shown and never award
                      points.
                    </Note>
                  {/if}
                  {#if feedStatus}<Note live>{feedStatus}</Note>{/if}
                {:else if tab === 'Windows'}
                  {#if locked}
                    {#if single}
                      <LabelValue>Full spectator window</LabelValue>
                    {:else}
                      <Layout kind="scroll">
                        {#each board.teams as team (team.id)}
                          <LabelValue>{team.name} · {players[team.id].length}</LabelValue>
                          {#each players[team.id] as entry (entry.id)}
                            {@const receiving = ready.some((item) => item.id === entry.id)}
                            <Layout kind="list-row">
                              <LabelValue>
                                {entry.name.trim().slice(0, 40) || names.get(entry.id)}
                              </LabelValue>
                              <Badge variant={receiving ? 'success' : 'warning'}>
                                {receiving
                                  ? audio === entry.id
                                    ? 'Video + audio'
                                    : 'Video'
                                  : 'Waiting'}
                              </Badge>
                            </Layout>
                          {/each}
                        {/each}
                      </Layout>
                    {/if}
                  {:else}
                    {#if single}
                      <Note>
                        Choose a window already showing the match, such as the multiplayer spectator
                        in osu!lazer. Everything in that window will be visible.
                      </Note>
                      {@render picker(observer)}
                    {:else}
                      <Note>
                        Choose one game window per player. Use the team controls for larger or
                        uneven sides.
                      </Note>
                      <Layout kind="scroll">
                        {#each board.teams as team (team.id)}
                          <Layout kind="between">
                            <LabelValue>{team.name} · {players[team.id].length}</LabelValue>
                            <Button
                              size="sm"
                              variant="secondary"
                              id={pickerId + '-add-' + team.id}
                              aria-label={'Add player to ' + team.name}
                              disabled={!editable}
                              onclick={() => {
                                players[team.id].push(slot());
                                countLayout('custom');
                              }}
                            >
                              Add player
                            </Button>
                          </Layout>
                          {#each players[team.id] as entry (entry.id)}
                            <Layout kind="field-action">
                              {@render picker(entry)}
                              <Button
                                variant="ghost"
                                size="sm"
                                aria-label={'Remove ' + names.get(entry.id)}
                                disabled={!editable ||
                                  players[team.id].length === 1 ||
                                  !!entry.feed}
                                onclick={() => remove(team.id, entry)}
                              >
                                <Icon name="X" />
                              </Button>
                            </Layout>
                          {/each}
                        {/each}
                      </Layout>
                    {/if}
                    {#if assigned && !live}<Note>
                        Stop capture to change source mode or team preset.
                      </Note>{/if}
                    <Checkbox
                      label="Request window audio"
                      description="Applies to the next window you choose. Availability varies by platform."
                      bind:checked={requestAudio}
                      disabled={!editable}
                    />
                  {/if}
                  {#if requestAudio || audioOptions.length > 1}
                    <Select label="Audio source" options={audioOptions} bind:value={audio} />
                    <Note>
                      Only the selected feed plays while on air. Capture this app’s audio once in
                      OBS.
                    </Note>
                  {/if}
                {/if}
                {#key studio}
                  <Artwork
                    bind:this={artwork}
                    {lobbyMedia}
                    {tab}
                    {studio}
                    {board}
                    {locked}
                    bind:brand
                    bind:screen
                    {book}
                  />
                  {#if tab === 'Scenes'}<SceneTools
                      {group}
                      {size}
                      {screen}
                      {book}
                      {createScene}
                      {deleteScene}
                      {showLayer}
                      {boxes}
                      active={air?.id === screen.id}
                    />{/if}
                {/key}
              </Layout>
            </Layout>
          </Layout>
        </Layout>
      </section>
    </div>
  {/if}
</Panel>
