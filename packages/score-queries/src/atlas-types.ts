/** Indexed in input order. Coordinates remain fixed across filters. */
export type ScoreMapData = {
  /** Empty for beatmaps, whose revisions and labels are resolved by index. */
  ids: string[];
  x: Float32Array;
  y: Float32Array;
  group: Uint16Array;
  tone: Uint8Array;
  width: number;
  height: number;
  regions: {
    mode: string;
    label: string;
    count: number;
    x: number;
    y: number;
    width: number;
    height: number;
  }[];
  coast?: string;
  districts: { path: string; tone: number; region: number }[];
  landmarks: { index: number; label: string; titleReading?: string; titleRomanized?: string }[];
  tags: string[];
};
