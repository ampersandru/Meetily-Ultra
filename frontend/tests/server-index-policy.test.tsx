import React from 'react';
import {act,create} from 'react-test-renderer';
import {test,expect,mock} from 'bun:test';
const events=new EventTarget();(globalThis as any).window={addEventListener:events.addEventListener.bind(events),removeEventListener:events.removeEventListener.bind(events)};
let session:any={address:'https://test/',user:{id:'alice'}};
const docs:Record<string,any>={alice:{revision:1,data:{videoEnabled:false,intervalSeconds:30}}};
mock.module('../src/lib/library-session',()=>({librarySession:()=>session}));
mock.module('../src/lib/server-api',()=>({connectionScope:(s:any)=>s.user.id,serverApi:{request:async(s:any,_path:string,method:string,body:any)=>{
 const doc=docs[s.user.id]??{revision:0,data:null};if(method==='PUT'){if(body.revision!==doc.revision)throw Error('conflict');return docs[s.user.id]={revision:doc.revision+1,data:body.data};}return structuredClone(doc);
}}}));
const {ServerIndexPolicySettings}=await import('../src/components/server/ServerIndexPolicySettings');
const video=(root:any)=>root.root.findAllByType('label').find((l:any)=>l.children.some((c:any)=>typeof c==='string'&&c==='Index video frames')).findByType('input');
const save=(root:any)=>root.root.findAllByType('button').find((b:any)=>b.props.children==='Save indexing settings');
test('indexing settings save to the account, reload on another client and isolate another account',async()=>{
 let a:any,b:any;await act(async()=>{a=create(<ServerIndexPolicySettings/>);});
 try{
 await act(async()=>video(a).props.onChange({target:{checked:true}}));await act(async()=>save(a).props.onClick());expect(docs.alice.data.videoEnabled).toBe(true);
 await act(async()=>{b=create(<ServerIndexPolicySettings/>);});expect(video(b).props.checked).toBe(true);
 docs.alice={...docs.alice,revision:3,data:{...docs.alice.data,videoEnabled:false}};await act(async()=>{events.dispatchEvent(new Event('focus'));});expect(video(b).props.checked).toBe(false);
 session={...session,user:{id:'bob'}};await act(async()=>b.update(<ServerIndexPolicySettings/>));expect(video(b).props.checked).toBe(false);expect(docs.bob).toBeUndefined();
 }finally{await act(async()=>{a.unmount();b?.unmount();});}
});
test('unsaved changes do not overwrite a concurrent save',async()=>{
 session={address:'https://test/',user:{id:'alice'}};let a:any;await act(async()=>{a=create(<ServerIndexPolicySettings/>);});
 try{await act(async()=>video(a).props.onChange({target:{checked:true}}));docs.alice={...docs.alice,revision:docs.alice.revision+1};await act(async()=>save(a).props.onClick());expect(a.root.findByProps({role:'alert'}).children.join('')).toContain('conflict');}finally{await act(async()=>a.unmount());}
});
