import type { Files } from './desktop';
import { decodeSkinText, encodeSkinText } from './layout-text';

export type Move = readonly [source: string, destination: string];
export const artworkExtension = /\.(?:png|jpe?g|webp)$/i;

export function pngName(name: string) {
  return name.replace(artworkExtension, '.png');
}

export function findPath(files: Files, name: string) {
  const key = name.toLowerCase();
  return Object.keys(files).find((existing) => existing.toLowerCase() === key);
}

function key(name: string) {
  return name.replaceAll('\\', '/').toLowerCase();
}

function editIni(data: string, translate: (name: string) => string | undefined) {
  let section = '';
  // Keep original line endings, inline comments and whitespace.
  return data.replace(/^[^\r\n]*/gm, (line) => {
    const heading = /^\s*\[([^\]]+)\]\s*(?:\/\/.*)?$/.exec(line);
    if (heading) section = heading[1]!.trim().toLowerCase();
    if (section !== 'mania' && section !== 'fonts') return line;
    const setting = /^([ \t]*([a-z0-9]+)[ \t]*:[ \t]*)(.*?)([ \t]*(?:\/\/.*)?)$/i.exec(line);
    if (!setting) return line;
    const property = setting[2]!;
    const artProperty =
      /^(?:(?:Key|Note)Image\d+[A-Z]?|Stage(?:Left|Right|Bottom|Hint|Light)|Lighting[NL]|WarningArrow)$/i;
    const fontProperty = /^(?:HitCircle|Score|Combo)Prefix$/i;
    if (!(section === 'mania' ? artProperty : fontProperty).test(property)) return line;
    const raw = setting[3]!;
    const quoted = raw.startsWith('"') && raw.endsWith('"');
    const replacement = translate(quoted ? raw.slice(1, -1) : raw);
    if (replacement === undefined) return line;
    return setting[1] + (quoted ? '"' + replacement + '"' : replacement) + setting[4];
  });
}

function editLayout(data: string, translate: (name: string) => string | undefined) {
  return data.replace(
    /("sprite_name"\s*:\s*)("(?:[^"\\]|\\.)*")/g,
    (original, prop: string, value: string) => {
      try {
        const replacement = translate(JSON.parse(value) as string);
        return replacement === undefined ? original : prop + JSON.stringify(replacement);
      } catch {
        return original;
      }
    },
  );
}

/** Rewrite known native image references only. Preserve unrelated configuration. */
export function updateArtworkReferences(files: Files, moves: Move[], aliases: Move[] = []) {
  if (!moves.length && !aliases.length) return files;
  const redirects = new Map<string, string>();
  for (const [source, destination] of moves) {
    if (source === destination) continue;
    redirects.set(key(source), destination);
    const oldStem = source.replace(artworkExtension, '');
    const newStem = destination.replace(artworkExtension, '');
    if (oldStem !== newStem) redirects.set(key(oldStem), newStem);
  }
  for (const [source, destination] of aliases) redirects.set(key(source), destination);
  const translate = (name: string) => redirects.get(key(name));
  const next = { ...files };
  for (const path of Object.keys(next)) {
    if (
      !/^(?:skin\.ini|mainhudcomponents\.json|playfield\.json|songselect\.json|results\.json)$/i.test(
        path,
      )
    )
      continue;
    const encoded = files[path]!;
    const data = decodeSkinText(encoded);
    const updated =
      path.toLowerCase() === 'skin.ini' ? editIni(data, translate) : editLayout(data, translate);
    if (updated !== data) next[path] = encodeSkinText(updated, encoded);
  }
  return next;
}
