 'use client';
import {librarySession} from '@/lib/library-session';
import {ServerVoiceLab} from './ServerVoiceLab';
import {useLabs} from '@/hooks/useLabs';
import {saveLabsPreferences} from '@/lib/labs';
export function BrowserLabsSettings(){const {labs}=useLabs();return <><section className="space-y-3 rounded-xl border border-af-border p-5"><h2 className="font-medium">Playback & transcript Labs</h2><p className="text-sm text-af-text-3">Saved to your server account and shared with connected clients. Timing needs word timestamps from the transcription provider.</p>{([['transcriptScrubbing','Waveform scrubbing and slow playback'],['wordTimestamps','Word highlighting and click to seek'],['cleanTranscript','Clean transcript display']] as const).map(([key,label])=><label key={key} className="flex gap-3 text-sm"><input type="checkbox" checked={labs[key]} onChange={e=>saveLabsPreferences({...labs,[key]:e.target.checked})}/>{label}</label>)}</section>{librarySession()&&<ServerVoiceLab showModelConfig={false}/>}</>;}
