import React from 'react';
import {act,create} from 'react-test-renderer';
import {expect,mock,test} from 'bun:test';
import {setLibrarySession} from '../src/lib/library-session';
let options:any={enabled:true,auto_upload:true,live:'server',post:'server'};
mock.module('@/lib/desktop-api',()=>({invoke:async(command:string,args:any)=>{if(command==='save_meetily_client_options')options=args.options;return options;}}));
mock.module('@/components/server/SttEndpointSelect',()=>({SttEndpointSelect:()=>null,BrowserTranscriptionProcessing:()=>null}));
const {ClientModeSettings}=await import('../src/components/server/ClientModeSettings');
test('download panels stay hidden for remote transcription and appear while either stage is local',async()=>{
 const oldStorage=(globalThis as any).localStorage;(globalThis as any).localStorage={setItem(){},getItem(){return null;},removeItem(){}};
 const oldWindow=(globalThis as any).window;(globalThis as any).window=new EventTarget();setLibrarySession({address:'https://fixture.test/',user:{id:'alice',role:'admin'},capabilities:{},expires_at:0} as any,true);let view:any;
 try{
 await act(async()=>{view=create(<ClientModeSettings localSettings={o=><p>Local downloads: {o.live}/{o.post}</p>}/>);});
 expect(JSON.stringify(view.toJSON())).not.toContain('Local downloads');
 const select=(index:number,value:string)=>act(async()=>view.root.findAllByType('select')[index].props.onChange({target:{value}}));
 await select(0,'local');expect(JSON.stringify(view.toJSON())).toContain('Local downloads');
 await select(1,'local');await select(0,'server');expect(JSON.stringify(view.toJSON())).toContain('Local downloads');
 await select(1,'server');expect(JSON.stringify(view.toJSON())).not.toContain('Local downloads');
 }finally{if(view)await act(async()=>view.unmount());setLibrarySession(null,false);(globalThis as any).window=oldWindow;(globalThis as any).localStorage=oldStorage;}
});
