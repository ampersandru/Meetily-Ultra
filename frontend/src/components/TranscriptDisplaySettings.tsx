"use client";
import {LiveGuestFilterSetting} from './LiveGuestFilterSetting';
import {FeatureSettingsSwitch} from './FeatureSettingsSwitch';
import {TranscriptLineLimitSetting} from './TranscriptLineLimitSetting';
export function TranscriptDisplaySettings(){return <section className="space-y-5 rounded-2xl border border-af-border p-5"><h3 className="font-medium">Transcript display</h3><LiveGuestFilterSetting compact/><FeatureSettingsSwitch compact feature="cleanTranscript" title="Clean Transcript" description="Hide hesitations and repeated words in the display and use clean text for new summaries. Saved text stays verbatim."/><TranscriptLineLimitSetting compact/></section>;}
