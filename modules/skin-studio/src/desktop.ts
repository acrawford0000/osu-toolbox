export type Files = Record<string, string>;
export type StudioBridge = {
  open(id: string | null, folder?: boolean): Promise<Files | null>;
  assets(): Promise<Files | null>;
  export(name: string, files: Files): Promise<boolean>;
  active(active: boolean): Promise<void>;
  listen(accept: (token: number, names: string[]) => void): Promise<() => void>;
  drop(token: number): Promise<Files>;
};
