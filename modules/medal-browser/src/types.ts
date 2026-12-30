export type Medal = {
  id: number;
  name: string;
  category: string;
  mode: string;
  description: string;
  picture?: string;
  solution?: string;
};
export type Progress = {
  id: number;
  username: string;
  updated: number;
  awards: { id: number; earned: string }[];
};
export type OpenNearby = (award: {
  medal: string;
  username: string;
  playerId: number;
  earned: string;
}) => void;
export type Catalog = { updated: number; medals: Medal[] };
