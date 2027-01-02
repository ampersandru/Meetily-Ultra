import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
Object.assign(globalThis, { React, sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
  window: { addEventListener() {}, removeEventListener() {} } });
let rejectPrepare = false;
let provider="cohere";
let helperLive:string|null=null;
const calls: string[] = [];
const start = mock(async () => {});
mock.module('@tauri-apps/api/core', () => ({ invoke: async (name: string) => {
  calls.push(name);
  if(name==='get_meetily_client_options')return helperLive?{enabled:true,live:helperLive}:null;
  if (['cohere_prepare_model','tinyasr_prepare_model'].includes(name) && rejectPrepare) throw new Error('Cohere runtime missing');
} }));
mock.module('@/contexts/TranscriptContext', () => ({ useTranscripts: () => ({ clearTranscripts() {}, setMeetingTitle() {} }) }));
mock.module('@/components/Sidebar/SidebarProvider', () => ({ useSidebar: () => ({ setIsMeetingActive() {}, meetings: [] }) }));
mock.module('@/contexts/ConfigContext', () => ({ useConfig: () => ({ selectedDevices: {}, transcriptModelConfig: { provider, model: provider==='tinyasr'?'tinyasr-en-ru-uk':'cohere-nano-Q8_0' } }) }));
mock.module('@/contexts/RecordingStateContext', () => ({ RecordingStatus: { STARTING: 'starting', ERROR: 'error', IDLE: 'idle' }, useRecordingState: () => ({ setStatus() {} }) }));
mock.module('@/services/recordingService', () => ({ recordingService: { startRecordingWithDevices: start } }));
mock.module('@/lib/groups', () => ({ readPendingGroup: () => null, writePendingGroup() {}, PENDING_GROUP_KEY: 'pending', PENDING_GROUP_EVENT: 'pending-event' }));
mock.module('@/lib/live-session', () => ({ automaticTitle: () => 'Fixture', beginLiveSession() {} }));
mock.module('@/lib/meeting-automation', () => ({ beginAutomatedRecording() {}, endAutomatedRecording() {}, takeAutomatedStart: () => null }));
mock.module('@/lib/analytics', () => ({ default: { trackButtonClick() {} } }));
mock.module('@/lib/recordingNotification', () => ({ showRecordingNotification: async () => {} }));
mock.module('sonner', () => ({ toast: Object.assign(() => {}, { error() {}, info() {} }) }));
const { useRecordingStart } = await import('../src/hooks/useRecordingStart');
let state: ReturnType<typeof useRecordingStart>;
let root: ReactTestRenderer;
function Harness() { state = useRecordingStart(false, () => {}); return <div />; }
afterEach(async () => { await act(async () => root?.unmount()); calls.length = 0; start.mockClear(); rejectPrepare = false;helperLive=null;provider="cohere"; });
test('record button prepares Cohere rather than incorrectly loading Whisper', async () => {
  await act(async () => { root = create(<Harness />); });
  await act(async () => state.handleRecordingStart());
  expect(calls).toContain('cohere_prepare_model');
  expect(calls.some(c => c.startsWith('whisper_') || c.startsWith('parakeet_'))).toBe(false);
  expect(start).toHaveBeenCalledTimes(1);
});
test('Cohere preparation failure blocks capture and never loads a fallback engine', async () => {
  rejectPrepare = true;
  await act(async () => { root = create(<Harness />); });
  await act(async () => state.handleRecordingStart());
  expect(start).not.toHaveBeenCalled();
  expect(calls).toEqual(['get_meetily_client_options','check_transcription_runtime', 'cohere_prepare_model']);
});

test('recording-only helper captures without preparing a local STT model',async()=>{
  helperLive='off';rejectPrepare=true;
  await act(async()=>{root=create(<Harness/>);});
  await act(async()=>state.handleRecordingStart());
  expect(calls).toEqual(['get_meetily_client_options']);
  expect(start).toHaveBeenCalledTimes(1);
});

test('TinyASR start validates TinyASR and never enters the Whisper fallback',async()=>{
 provider="tinyasr";
 await act(async()=>{root=create(<Harness/>);});await act(async()=>state.handleRecordingStart());
 expect(calls).toContain("tinyasr_prepare_model");
 expect(calls.some(c=>c.startsWith("whisper_")||c.startsWith("parakeet_")||c.startsWith("cohere_"))).toBe(false);
 expect(start).toHaveBeenCalledTimes(1);
});
test('TinyASR prepare failure preserves the selected engine and blocks capture',async()=>{
 provider="tinyasr";rejectPrepare=true;
 await act(async()=>{root=create(<Harness/>);});await act(async()=>state.handleRecordingStart());
 expect(start).not.toHaveBeenCalled();
 expect(calls).toEqual(["get_meetily_client_options","check_transcription_runtime","tinyasr_prepare_model"]);
});
