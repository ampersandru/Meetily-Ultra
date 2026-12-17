import { afterEach, beforeEach, describe, expect, mock, test } from 'bun:test';
import { setLibrarySession } from '../../src/lib/library-session';
import { serverApi } from '../../src/lib/server-api';
import { readGroupLayout, saveDefaultGroupLayout, writeGroupLayout } from '../../src/lib/group-layout-storage';

const sessionA = {
  address: 'https://server.test/',
  user: { id: 'user-a', username: 'alice', role: 'member' as const, disabled:false },
  capabilities: {api_version:1,library_scope:"private",features:{multi_user:true,user_admin:true,remote_library:true,uploads:true,remote_transcription:true}},
  expires_at: 0,
};

const sessionB = {
  address: 'https://server.test/',
  user: { id: 'user-b', username: 'bob', role: 'member' as const, disabled:false },
  capabilities: {api_version:1,library_scope:"private",features:{multi_user:true,user_admin:true,remote_library:true,uploads:true,remote_transcription:true}},
  expires_at: 0,
};

describe('remote group-layout-storage', () => {
  const originalRequest = serverApi.request;
  let prefsByUser: Record<string, { data: { layout?: unknown } | null; revision: number }>;
  let groupsByUser: Record<string, Record<string, { id: string; name: string; metadata?: Record<string, unknown> }>>;

  beforeEach(() => {
    prefsByUser = {
      'user-a': { data: null, revision: 0 },
      'user-b': { data: null, revision: 0 },
    };
    groupsByUser = {
      'user-a': {
        g1: { id: 'g1', name: 'Existing Custom', metadata: { layout: [{ i: 'custom' }] } },
        g2: { id: 'g2', name: 'Existing Default', metadata: {} },
      },
      'user-b': {
        g1: { id: 'g1', name: 'Bob Group', metadata: {} },
      },
    };

    serverApi.request = mock(async (session, path, method = 'GET', body?: any) => {
      const uid = session.user.id;
      if(path==='api/v1/group-layout/default' && method==='POST'){
        const pref=prefsByUser[uid]; if(pref.revision!==body.revision)throw new Error('409 conflict');
        for(const g of Object.values(groupsByUser[uid])) if(body.applyToExisting||g.metadata?.layout==null)g.metadata={...g.metadata,layout:body.applyToExisting?body.layout:pref.data?.layout??[]};
        prefsByUser[uid]={revision:pref.revision+1,data:{layout:body.layout}};return prefsByUser[uid];
      }
      if (path === 'api/v1/workspace/preferences/group-default-layout') {
        if (method === 'GET') return prefsByUser[uid];
        if (method === 'PUT') {
          const current = prefsByUser[uid];
          if (body.revision !== current.revision) throw new Error('409 conflict');
          prefsByUser[uid] = { data: body.data, revision: current.revision + 1 };
          return prefsByUser[uid];
        }
      }
      if (path.startsWith('api/v1/groups/')) {
        const id = decodeURIComponent(path.replace('api/v1/groups/', ''));
        const group = groupsByUser[uid]?.[id];
        if (!group) throw new Error('404 group not found');
        if (method === 'GET') return group;
        if (method === 'PUT') {
          groupsByUser[uid][id] = { ...group, name: body.name, metadata: body.metadata };
          return groupsByUser[uid][id];
        }
      }
      throw new Error(`Unexpected request: ${method} ${path}`);
    }) as typeof serverApi.request;
  });

  afterEach(() => {
    setLibrarySession(null, false);
    serverApi.request = originalRequest;
  });

  test('new-groups-only snapshots previous default onto existing groups and isolates accounts', async () => {
    setLibrarySession(sessionA, true);
    prefsByUser['user-a'] = { data: { layout: [{ i: 'old-default' }] }, revision: 1 };

    const nextDefault = [{ i: 'new-default' }];
    await saveDefaultGroupLayout(nextDefault, ['g1', 'g2'], false);

    expect(groupsByUser['user-a'].g1.metadata?.layout).toEqual([{ i: 'custom' }]);
    expect(groupsByUser['user-a'].g2.metadata?.layout).toEqual([{ i: 'old-default' }]);
    expect(prefsByUser['user-a'].data?.layout).toEqual(nextDefault);
    expect(prefsByUser['user-b'].data).toBeNull();

    // A newly created group with no metadata.layout inherits user-a's new default
    groupsByUser['user-a'].g3 = { id: 'g3', name: 'Brand New', metadata: {} };
    expect(await readGroupLayout('meetily:group-layout:g3')).toEqual(nextDefault);

    // Account B does not see Account A's default
    setLibrarySession(sessionB, true);
    expect(await readGroupLayout('meetily:group-layout:g1')).toEqual([]);
  });

  test('applyToExisting updates all existing groups and default preference', async () => {
    setLibrarySession(sessionA, true);
    const shared = [{ i: 'shared' }];
    await saveDefaultGroupLayout(shared, ['g1', 'g2'], true);

    expect(groupsByUser['user-a'].g1.metadata?.layout).toEqual(shared);
    expect(groupsByUser['user-a'].g2.metadata?.layout).toEqual(shared);
    expect(prefsByUser['user-a'].data?.layout).toEqual(shared);
  });

  test('rejects write if account session changes mid-flight', async () => {
    setLibrarySession(sessionA, true);
    serverApi.request = mock(async (_session, path, method = 'GET') => {
      if (method === 'GET' && path === 'api/v1/groups/g1') {
        setLibrarySession(sessionB, true);
        return groupsByUser['user-a'].g1;
      }
      throw new Error('Should not mutate after session switch');
    }) as typeof serverApi.request;

    await expect(writeGroupLayout('meetily:group-layout:g1', [{ i: 'x' }])).rejects.toThrow(
      'Server account session changed',
    );
  });
});
