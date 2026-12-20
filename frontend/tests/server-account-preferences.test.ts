import {test,expect,mock} from 'bun:test';
const store=new Map<string,string>();const events=new EventTarget();
const storage={getItem:(k:string)=>store.get(k)??null,setItem:(k:string,v:string)=>store.set(k,String(v)),removeItem:(k:string)=>store.delete(k)};
Object.assign(globalThis,{localStorage:storage,window:Object.assign(events,{localStorage:storage}),document:{documentElement:{setAttribute:()=>{},classList:{toggle:()=>{}}}}});
const profiles:any={alice:{data:{userName:'Alice',theme:'charcoal',hideGuest:false,cleanTranscript:true,transcriptScrubbing:false},revision:1},bob:{data:{userName:'Bob',theme:'midnight',hideGuest:true},revision:1}};
const writes:any[]=[];
mock.module('../src/lib/server-api',()=>({isNative:()=>false,connectionScope:(s:any)=>s.user.id,serverApi:{request:async(s:any,_path:string,method:string,patch:any)=>{if(method==='PATCH'){writes.push([s.user.id,patch]);profiles[s.user.id]={data:{...profiles[s.user.id].data,...patch},revision:profiles[s.user.id].revision+1};}return structuredClone(profiles[s.user.id]);}}}));
const {activateServer,activateLocal}=await import('../src/lib/library-session');const {saveAccountPreferences}=await import('../src/lib/account-preference-events');
test('server is authoritative across accounts while Local and hardware preferences remain isolated',async()=>{
 store.set('meetily_theme','vanilla');store.set('meetily_user_name','Local owner');store.set('meetily-labs-v1',JSON.stringify({parakeetGpu:true,cleanTranscript:false}));store.set('summaryLanguageDefault','fr');store.set('meetily-hide-guest-live-v1','1');
 try{
 await activateServer({address:'https://server.test/',user:{id:'alice'}} as any);expect(store.get('meetily_theme')).toBe('charcoal');expect(store.get('meetily_user_name')).toBe('Alice');expect(JSON.parse(store.get('meetily-labs-v1')!).parakeetGpu).toBe(true);
 await saveAccountPreferences({theme:'vanilla',summaryLanguage:'es'});expect(profiles.alice.data.summaryLanguage).toBe('es');expect(writes.at(-1)[0]).toBe('alice');
 profiles.alice={data:{...profiles.alice.data,theme:'charcoal',hideGuest:true},revision:3};events.dispatchEvent(new Event('focus'));await new Promise(r=>setTimeout(r,0));expect(store.get('meetily_theme')).toBe('charcoal');expect(store.get('meetily-hide-guest-live-v1')).toBe('1');
 await activateServer({address:'https://server.test/',user:{id:'bob'}} as any);expect(store.get('meetily_user_name')).toBe('Bob');expect(store.get('meetily_theme')).toBe('midnight');expect(store.get('summaryLanguageDefault')).toBeUndefined();expect(profiles.bob.data.summaryLanguage).toBeUndefined();
 }finally{await activateLocal();}
 expect(store.get('meetily_theme')).toBe('vanilla');expect(store.get('meetily_user_name')).toBe('Local owner');expect(store.get('summaryLanguageDefault')).toBe('fr');expect(JSON.parse(store.get('meetily-labs-v1')!).cleanTranscript).toBe(false);
});
