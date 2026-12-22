import React from 'react';
import {act,create} from 'react-test-renderer';
import {expect,mock,test} from 'bun:test';
import {setLibrarySession} from '../src/lib/library-session';
import {serverApi} from '../src/lib/server-api';
let source='';const calls:any[]=[];
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{calls.push([command,args]);if(command==='api_get_model_config')return null;if(args?.method==='PUT')source=args.body.source;return {source};}}));
const {ServerModelSection}=await import('../src/components/server/ServerSettings');
const session:any={address:'https://fixture.test/',user:{id:'alice',role:'admin'},capabilities:{},expires_at:0};
test('connected desktop shows local downloads inline only for the local choice; browser stays endpoint-only',async()=>{
 const original=serverApi.request;const oldWindow=(globalThis as any).window;
 serverApi.request=mock(async()=>({providers:[{id:'fixture-chat',kind:'summary',model:'fixture'}],summary:{id:'fixture-chat'}})) as any;
 setLibrarySession(session,true);let view:any;
 try{
 (globalThis as any).window={__TAURI_INTERNALS__:{}};
 await act(async()=>{view=create(<ServerModelSection task="summary" endpointSettings={<p>Endpoint preferences</p>} localSettings={<p>Local summary downloads</p>}/>);});
 expect(view.root.findAllByType('option').some((o:any)=>o.props.value==='local')).toBe(true);expect(JSON.stringify(view.toJSON())).not.toContain('Local summary downloads');
 await act(async()=>view.root.findByType('select').props.onChange({target:{value:'local'}}));
 expect(JSON.stringify(view.toJSON())).toContain('Local summary downloads');expect(JSON.stringify(view.toJSON())).not.toContain('Endpoint preferences');expect(view.root.findAllByType('details')).toHaveLength(0);expect(calls.findLast(c=>c[1]?.method==='PUT')[1].body.scope).toBe('https://fixture.test/|alice');
 await act(async()=>view.root.findByType('select').props.onChange({target:{value:'server:fixture-chat'}}));expect(JSON.stringify(view.toJSON())).not.toContain('Local summary downloads');
 await act(async()=>view.unmount());view=null;(globalThis as any).window={};
 await act(async()=>{view=create(<ServerModelSection task="summary" endpointSettings={<p>Endpoint preferences</p>} localSettings={<p>Local summary downloads</p>}/>);});expect(view.root.findAllByType('option').some((o:any)=>o.props.value==='local')).toBe(false);
 }finally{if(view)await act(async()=>view.unmount());(globalThis as any).window=oldWindow;serverApi.request=original;setLibrarySession(null,false);}
});
