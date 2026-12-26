export type Medal = {
  id: number;
  name: string;
  category: string;
  mode: string;
  description: string;
  picture?: string;
};
export type Progress = {
  id: number;
  username: string;
  updated: number;
  awards: { id: number; earned: string }[];
};
export type Catalog = { updated: number; medals: Medal[] };
