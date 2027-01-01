export type Version = {
  version: number;
  created: number; // Unix milliseconds
  label: string;
};
export type Copy = {
  id: number;
  name: string; // file name
  title: string; // title and difficulty
  version: number;
};
export type Snapshot = {
  song?: {
    title: string;
    titleReading?: string | null;
    titleRomanized?: string | null;
    difficulty: string;
  };
  copy: Copy; // current head
  shown: number; // version being inspected
  times: number[]; // start times in ms, in original file order
  ends: number[]; // circles end at their start
  kinds: ('circle' | 'slider' | 'spinner' | 'hold')[];
  history: Version[]; // newest first
};
export type Preview = { offset: number; times: number[]; ends: number[]; token: string };
export interface Mapping {
  list(): Promise<Copy[]>;
  validate(file: File): Promise<void>;
  open(file?: File): Promise<Snapshot>; // omitted file creates Glass Harbor example at v2
  read(id: number, version?: number): Promise<Snapshot>; // omit for current head
  preview(copy: Copy, offset: number): Promise<Preview>;
  apply(copy: Copy, preview: Preview): Promise<Snapshot>;
  restore(copy: Copy, version: number): Promise<Snapshot>; // undo uses head - 1
  remove(copy: Copy): Promise<void>;
  cancel(): Promise<void>; // cancel preview or validation
}
