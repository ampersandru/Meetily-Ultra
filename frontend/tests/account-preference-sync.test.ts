import {test,expect} from 'bun:test';
import {AccountPreferenceSync} from '../src/lib/account-preference-sync';
const deferred=<T>()=>{let resolve!:(v:T)=>void;const promise=new Promise<T>(r=>resolve=r);return {promise,resolve};};
test('field patches preserve unrelated settings and a late initial read cannot erase a saved choice',async()=>{
 const initial=deferred<any>();const applied:any[]=[];let data:any={userName:'Alex',theme:'midnight'};let revision=1;
 const sync=new AccountPreferenceSync(async<T>(path:string,method?:string,body?:unknown)=>{if(!method)return initial.promise as Promise<T>;data={...data,...body as object};return {data,revision:++revision} as T;},d=>applied.push(d),()=>{},()=>true);
 const refresh=sync.refresh();await sync.save({theme:'vanilla'});initial.resolve({data:{theme:'charcoal'},revision:1});await refresh;
 expect(applied.at(-1)).toMatchObject({theme:'vanilla',userName:'Alex'});sync.stop();
});
test('failed changes remain retryable, while account switching cannot send queued writes or apply old responses',async()=>{
 let fail=true;const applied:any[]=[];const statuses:any[]=[];let calls=0;
 const sync=new AccountPreferenceSync(async<T>(_p:string,_m?:string,body?:unknown)=>{calls++;if(fail)throw new Error('offline');return {data:body,revision:1} as T;},d=>applied.push(d),s=>statuses.push(s),()=>true);
 await expect(sync.save({hideGuest:true})).rejects.toThrow('offline');expect(statuses.at(-1).state).toBe('error');fail=false;await sync.retry();expect(applied.at(-1).hideGuest).toBe(true);expect(calls).toBe(2);sync.stop();
 const pending=deferred<any>();let current=true;const oldApplied:any[]=[];let oldCalls=0;
 const old=new AccountPreferenceSync(async<T>()=>{oldCalls++;return pending.promise as Promise<T>;},d=>oldApplied.push(d),()=>{},()=>current);
 const first=old.save({theme:'vanilla'});const second=old.save({hideGuest:true});await Promise.resolve();current=false;old.stop();pending.resolve({data:{theme:'vanilla'},revision:2});await first;await expect(second).rejects.toThrow('account changed');expect(oldCalls).toBe(1);expect(oldApplied).toEqual([]);
});
