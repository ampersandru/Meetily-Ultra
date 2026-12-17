import 'fake-indexeddb/auto';
import {expect,mock,test} from 'bun:test';
import {createHash} from 'node:crypto';
const calls:Array<[string,string,any,string]> = [];
let uploaded:Uint8Array=new Uint8Array();let receivedManifest:any;let failOnce=true;
mock.module('../src/lib/server-api',()=>({connectionScope:(s:any)=>`${s.address}|${s.user.id}`,browserRequest:async(path:string,method:string,body:any,user:string)=>{
 calls.push([path,method,body,user]);
 if(path==='api/v1/meetings'){
   if(receivedManifest)expect(body).toEqual(receivedManifest);else receivedManifest=structuredClone(body);
   return {id:'remote-one',assets:body.assets.map((asset:any)=>({...asset,id:'remote-asset',offset:uploaded.length,complete:false}))};
 }
 if(path.includes('/chunks')){
   const offset=Number(new URLSearchParams(path.split('?')[1]).get('offset'));expect(offset).toBe(uploaded.length);
   if(uploaded.length>0&&failOnce){failOnce=false;throw new Error('network interrupted');}
   const data=new Uint8Array(await body.arrayBuffer());const next=new Uint8Array(uploaded.length+data.length);next.set(uploaded);next.set(data,uploaded.length);uploaded=next;
   return {offset:uploaded.length};
 }
 return {};
}}));
const {importBrowserFiles,uploadBrowserTake,browserTakes,deleteBrowserTake}=await import('../src/lib/browser-meetings');
const session:any={address:'https://server/',user:{id:'alice'}};
test('browser package persists by account, resumes without duplicate bytes, and keeps original digest',async()=>{
 const original=new Uint8Array(5*1024*1024+19);original.fill(42);
 const file=new File([original],'fixture.wav',{type:'audio/wav'});
 const take=await importBrowserFiles(session,[file],'Synthetic browser import');
 expect(await browserTakes('https://server/|bob')).toHaveLength(0);
 expect(await browserTakes('https://server/|alice')).toHaveLength(1);
 await expect(uploadBrowserTake({...session,user:{id:'bob'}},take,()=>{})).rejects.toThrow('original account');
 await expect(uploadBrowserTake(session,take,()=>{})).rejects.toThrow('network interrupted');
 expect(uploaded.length).toBe(4*1024*1024);
 const restored=(await browserTakes('https://server/|alice'))[0];
 expect(await uploadBrowserTake(session,restored,()=>{})).toBe('remote-one');
 expect(uploaded).toEqual(original);
 expect(receivedManifest.assets[0].sha256).toBe(createHash('sha256').update(original).digest('hex'));
 expect(calls.every(call=>call[3]==='alice')).toBe(true);
 const completed=(await browserTakes('https://server/|alice'))[0];expect(completed.state).toBe('uploaded');
 await deleteBrowserTake(completed);expect(await browserTakes('https://server/|alice')).toHaveLength(0);
 expect(uploaded).toEqual(original);
});
