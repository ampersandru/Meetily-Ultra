import React from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';
import { afterEach, expect, mock, test } from 'bun:test';
import { defaultCohereLabs } from '../src/lib/cohere-labs';
Object.assign(globalThis,{React});
Object.assign(globalThis,{window:new EventTarget()});
let saved={...defaultCohereLabs}; let fail=false;
const calls:Array<[string,any]>=[];
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{
 calls.push([command,args]);
 if(command==='get_cohere_labs')return {...saved};
 if(command==='cohere_get_available_models')return [{name:saved.alignmentModel,family:'nano',quant:'Q8_0',size_mb:527,status:'Available'},{name:'cohere-transcribe-2.0-Q8_0',family:'full',quant:'Q8_0',size_mb:2352,status:'Available'}];
 if(fail)throw 'Could not save Labs preference';
 if(command==='set_cohere_lab_feature')saved={...saved,[args.feature]:args.enabled};
 if(command==='set_cohere_alignment_model')saved={...saved,alignmentModel:args.name};
 return {...saved};
}}));
mock.module('@/components/ui/switch',()=>({Switch:(p:any)=><button {...p}/>}));
const { CohereLabsSettings }=await import('../src/components/CohereLabsSettings');
let root:ReactTestRenderer;
afterEach(async()=>{await act(async()=>root?.unmount());saved={...defaultCohereLabs};fail=false;calls.length=0;});
test('all six experimental controls start off without changing model selections',async()=>{
 await act(async()=>{root=create(<CohereLabsSettings/>);});
 const toggles=root.root.findAllByType('button');expect(toggles).toHaveLength(6);
 expect(toggles.every(t=>!t.props.checked && !t.props.disabled)).toBe(true);
 expect(calls.some(([c])=>c.includes('save_transcript')||c==='cohere_prepare_model')).toBe(false);
});
test('native persistence survives settings remount and highlighting stays separate',async()=>{
 await act(async()=>{root=create(<CohereLabsSettings/>);});
 await act(async()=>root.root.findByProps({'aria-label':'Always save Cohere post-call word timings'}).props.onCheckedChange(true));
 expect(calls).toContainEqual(['set_cohere_lab_feature',{feature:'postWordTimings',enabled:true}]);
 expect(calls.some(([c])=>c==='set_word_timestamps_enabled')).toBe(false);
 await act(async()=>root.unmount());await act(async()=>{root=create(<CohereLabsSettings/>);});
 expect(root.root.findByProps({'aria-label':'Always save Cohere post-call word timings'}).props.checked).toBe(true);
});
test('Whisper alignment exposes exact model choice and failed saves retain the old state',async()=>{
 await act(async()=>{root=create(<CohereLabsSettings/>);});
 await act(async()=>root.root.findByProps({'aria-label':'Whisper text with Cohere word alignment'}).props.onCheckedChange(true));
 await act(async()=>root.root.findByProps({'aria-label':'Cohere alignment model'}).props.onChange({target:{value:'cohere-transcribe-2.0-Q8_0'}}));
 expect(saved.alignmentModel).toBe('cohere-transcribe-2.0-Q8_0');
 fail=true;
 await act(async()=>root.root.findByProps({'aria-label':'Cohere post-call batches'}).props.onCheckedChange(true));
 expect(root.root.findByProps({'aria-label':'Cohere post-call batches'}).props.checked).toBe(false);
 expect(root.root.findByProps({role:'alert'}).props.children).toContain('Could not save');
});
