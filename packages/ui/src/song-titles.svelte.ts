import type { Song } from './music';

const key = 'osu-toolbox.japanese-song-titles';
const options = [
  { value: 'original', label: 'Original titles' },
  { value: 'supplied', label: 'Prefer supplied romaji' },
  { value: 'estimated', label: 'Prefer estimated romaji' },
] as const;

function mode(value: string | null) {
  return options.find((option) => option.value === value)?.value ?? 'original';
}

export const songTitles = $state({
  options,
  mode: mode(null),
  saved: true,
  set(value: string) {
    songTitles.mode = mode(value);
    try {
      localStorage.setItem(key, songTitles.mode);
      songTitles.saved = true;
    } catch {
      songTitles.saved = false;
    }
  },
  watch() {
    try {
      songTitles.mode = mode(localStorage.getItem(key));
    } catch {
      songTitles.saved = false;
    }
    function sync(event: StorageEvent) {
      if (event.key === key || event.key === null) {
        songTitles.mode = mode(event.newValue);
        songTitles.saved = true;
      }
    }
    window.addEventListener('storage', sync);
    return () => window.removeEventListener('storage', sync);
  },
});

const japanese = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
const kana = /[\p{Script=Hiragana}\p{Script=Katakana}]/u;
const otherScript =
  /[^\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Latin}\p{Script=Common}\p{Script=Inherited}]/u;

function latinTitle(value?: string | null) {
  const text = value?.trim();
  return text && /\p{Script=Latin}/u.test(text) && !japanese.test(text) && !otherScript.test(text)
    ? text
    : undefined;
}

/** Presentation only. Keep the original for search, sorting, exports and identity. */
export function songTitle(
  { title, titleReading, titleRomanized }: Pick<Song, 'title' | 'titleReading' | 'titleRomanized'>,
  preference = songTitles.mode,
) {
  if (preference === 'original' || !japanese.test(title) || otherScript.test(title)) return title;
  const latin = latinTitle(titleRomanized);
  if (preference === 'supplied' && latin) return latin;
  const estimate = latinTitle(titleReading);
  if (!estimate) return latin || title;
  // Han alone cannot tell us the language, let alone a name's intended reading.
  if (!kana.test(title)) return preference === 'estimated' ? estimate + ' (' + title + ')' : title;
  return estimate;
}
