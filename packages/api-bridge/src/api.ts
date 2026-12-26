import { invoke, isTauri } from '@tauri-apps/api/core';

export interface ConnectionState {
  connected: boolean;
  enabled: boolean;
  saved: boolean;
  clientId: string;
  message: string;
}

export const defaultUsername = () => invoke<string>('default_username');

// Session tokens and saved secrets stay behind the native API boundary.
export const api = isTauri()
  ? {
      status: () => invoke<ConnectionState>('osu_api_status'),
      restore: () => invoke<ConnectionState>('osu_api_restore'),
      connect: (clientId: string, clientSecret: string) =>
        invoke<ConnectionState>('osu_api_connect', { clientId, clientSecret }),
      disconnect: () => invoke<ConnectionState>('osu_api_disconnect'),
      forget: () => invoke<ConnectionState>('osu_api_forget'),
      register: () => invoke<void>('osu_api_register'),
    }
  : undefined;
