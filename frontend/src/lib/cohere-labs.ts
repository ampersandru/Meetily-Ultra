import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
export interface CohereLabs {
  wordSpeakerTurns:boolean; shortContext:boolean; postWordTimings:boolean;
  longContext:boolean; smallBatches:boolean; alignWhisper:boolean; alignmentModel:string;
}
export type CohereLabFeature = Exclude<keyof CohereLabs, 'alignmentModel'>;
export const COHERE_LABS_CHANGED = 'meetily-cohere-labs-changed';
export const defaultCohereLabs:CohereLabs = { wordSpeakerTurns:false, shortContext:false, postWordTimings:false,
  longContext:false, smallBatches:false, alignWhisper:false, alignmentModel:'cohere-transcribe-2.0-nano-Q8_0' };
export function notifyCohereLabs(settings:CohereLabs) {
  window.dispatchEvent(new CustomEvent(COHERE_LABS_CHANGED,{detail:settings}));
}
export function useCohereLabs() {
  const [settings,setSettings]=useState<CohereLabs>(defaultCohereLabs);
  useEffect(()=>{
    let disposed=false;
    const receive=(e:Event)=>setSettings((e as CustomEvent<CohereLabs>).detail);
    window.addEventListener(COHERE_LABS_CHANGED,receive);
    void invoke<CohereLabs>('get_cohere_labs').then(s=>{if(!disposed && s)setSettings(s);}).catch(()=>{});
    return ()=>{disposed=true;window.removeEventListener(COHERE_LABS_CHANGED,receive);};
  },[]);
  return settings;
}
