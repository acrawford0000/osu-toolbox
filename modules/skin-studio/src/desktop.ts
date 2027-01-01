export type Files = Record<string, string>;
export type SkinCatalogEntry = {
  id: string;
  files: { name: string; bytes: number }[];
  fps?: number;
};
export type StudioBridge = {
  fullscreen?: (action: 'toggle' | 'exit') => Promise<boolean>;
  open(id: string | null, folder?: boolean): Promise<Files | null>;
  catalog(ids: string[]): Promise<SkinCatalogEntry[]>;
  members(id: string, names: string[]): Promise<Files>;
  sample?: () => Promise<string | undefined>;
  /** Little-endian dimensions followed by RGBA8. Never send paths or original file bytes. */
  openImage?: (raster: Uint8Array) => Promise<void>;
  assets(): Promise<Files | null>;
  export(name: string, files: Files): Promise<boolean>;
  drop(token: number): Promise<Files>;
};
