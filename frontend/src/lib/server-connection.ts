import { invoke } from '@tauri-apps/api/core';

export interface ServerUser { id: string; username: string; role: 'admin' | 'member'; disabled: boolean }
export interface ServerConnection {
  address: string;
  user: ServerUser;
  expires_at: number;
  capabilities: {
    api_version: number;
    library_scope: string;
    features: { multi_user: boolean; user_admin: boolean; remote_library: boolean; uploads: boolean; remote_transcription: boolean };
  };
}

// Only public session metadata crosses IPC. Native Rust owns and revokes the token.
export const serverConnection = {
  status: () => invoke<ServerConnection | null>('get_meetily_server_connection'),
  connect: (address: string, username: string, password: string, remember = false) => invoke<ServerConnection>('connect_meetily_server', { address, username, password, remember }),
  browser: (address: string, remember: boolean) => invoke<ServerConnection>('connect_browser', { address, remember }),
  disconnect: () => invoke<void>('disconnect_meetily_server'),
  users: () => invoke<ServerUser[]>('list_meetily_server_users'),
  createUser: (username: string, password: string, role: ServerUser['role']) => invoke<ServerUser>('create_meetily_server_user', { username, password, role }),
  disableUser: (id: string) => invoke<void>('disable_meetily_server_user', { id }),
};
