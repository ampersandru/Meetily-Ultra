import {test,expect} from 'bun:test';
import {isInternalMeetingAsset} from '../src/lib/server-assets';
test('recording sidecars are hidden for new and legacy synced recordings',()=>{expect(isInternalMeetingAsset({kind:'recording_metadata',name:'metadata.json',key:'metadata.json'})).toBe(true);expect(isInternalMeetingAsset({kind:'attachment',name:'transcripts.json',key:'transcripts.json'})).toBe(true);});
test('a document explicitly attached by the user remains visible even with a sidecar filename',()=>{expect(isInternalMeetingAsset({kind:'attachment',name:'metadata.json',key:'attachment:fixture-digest'})).toBe(false);});
