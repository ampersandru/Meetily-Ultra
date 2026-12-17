import { afterEach, beforeEach, describe, expect, mock, test } from 'bun:test';
import React from 'react';
import TestRenderer, { act } from 'react-test-renderer';
import { setLibrarySession } from '@/lib/library-session';
import { serverApi } from '@/lib/server-api';
import { ServerVoiceLab } from '../src/components/server/ServerVoiceLab';
import { BrowserLabsSettings } from '../src/components/server/BrowserLabsSettings';
import { ServerDisplaySettings } from '../src/components/server/ServerSettings';

mock.module('@/lib/app-theme',()=>({useAppTheme:()=>['light',()=>{}],themeInfo:()=>({dark:false})}));
mock.module('@/components/settings/ThemePicker',()=>({ThemePicker:()=>null}));
mock.module('@/lib/transcript-layout',()=>({useTranscriptLeftAligned:()=>[false,()=>{}],useTranscriptHideSpeakerDots:()=>[false,()=>{}]}));
mock.module('@/hooks/useLabs',()=>({useLabs:()=>({labs:{voiceProfiles:true}})}));
const adminSession = {
  address: 'https://server.test/',
  user: { id: 'admin-1', username: 'admin', role: 'admin' as const, disabled:false },
  capabilities: {api_version:1,library_scope:"private",features:{multi_user:true,user_admin:true,remote_library:true,uploads:true,remote_transcription:true}},
  expires_at: 0,
};

function textOf(renderer: TestRenderer.ReactTestRenderer): string {
  return JSON.stringify(renderer.toJSON());
}

describe('Server voice settings deduplication', () => {
  const originalRequest = serverApi.request;

  beforeEach(() => {
    setLibrarySession(adminSession, true);
    serverApi.request = mock(async (_session, path: string) => {
      if (path === 'api/v1/voice-profiles') return [];
      if (path === 'api/v1/workspace/contacts') return [];
      if (path === 'api/v1/workspace/preferences/automation') return { data: { voice: false }, revision: 1 };
      if (path === 'api/v1/workspace/preferences/profile') return { data: { userName: 'Admin' }, revision: 1 };
      if (path === 'api/v1/voice-runtime') return { status: { state: 'ready' } };
      if (path === 'api/v1/model-settings') return {};
      if(path==='api/v1/providers'||path==='api/v1/runtime')return [];
      return {};
    }) as typeof serverApi.request;
  });

  afterEach(() => {
    setLibrarySession(null, false);
    serverApi.request = originalRequest;
  });

  test('ServerVoiceLab hides WeSpeaker runtime and model config when showModelConfig is false (Labs)', async () => {
    let renderer!: TestRenderer.ReactTestRenderer;
    await act(async () => {
      renderer = TestRenderer.create(<ServerVoiceLab showModelConfig={false} />);
    });
    const output = textOf(renderer);
    expect(output).toContain('Show voice learning controls on named speakers');
    expect(output).toContain('Voice profiles');
    expect(output).not.toContain('Built-in server WeSpeaker');
    await act(async () => {
      renderer.unmount();
    });
  });

  test('ServerVoiceLab shows WeSpeaker runtime when showModelConfig is true (Voice profiles)', async () => {
    let renderer!: TestRenderer.ReactTestRenderer;
    await act(async () => {
      renderer = TestRenderer.create(<ServerVoiceLab showModelConfig />);
    });
    const output = textOf(renderer);
    expect(output).toContain('Built-in server WeSpeaker');
    await act(async () => {
      renderer.unmount();
    });
  });

  test('BrowserLabsSettings renders Labs toggles without duplicate WeSpeaker runtime', async () => {
    let renderer!: TestRenderer.ReactTestRenderer;
    await act(async () => {
      renderer = TestRenderer.create(<BrowserLabsSettings />);
    });
    const output = textOf(renderer);
    expect(output).toContain('Playback & transcript Labs');
    expect(output).not.toContain('Built-in server WeSpeaker');
    await act(async () => {
      renderer.unmount();
    });
  });

  test('ServerDisplaySettings (General) does not render ServerVoiceLab or WeSpeaker runtime', async () => {
    let renderer!: TestRenderer.ReactTestRenderer;
    await act(async () => {
      renderer = TestRenderer.create(<ServerDisplaySettings />);
    });
    const output = textOf(renderer);
    expect(output).toContain('Your name');
    expect(output).not.toContain('Lab: server voice names');
    expect(output).not.toContain('Built-in server WeSpeaker');
    await act(async () => {
      renderer.unmount();
    });
  });
});
