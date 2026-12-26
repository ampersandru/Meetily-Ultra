'use client';
import {useEffect,useState,type FormEvent} from 'react';
import {useRouter} from 'next/navigation';
import {serverApi,isNative} from '@/lib/server-api';
import {serverConnection,type ServerConnection} from '@/lib/server-connection';
import {activateServer,activateLocal} from '@/lib/library-session';

const button='rounded-lg border border-af-border px-3 py-2 text-sm text-af-text hover:bg-af-hover disabled:opacity-50';
const field='w-full rounded-lg border border-af-border bg-af-panel px-3 py-2 text-sm text-af-text';
export function ServerApp(){
  const [sso,setSso]=useState(false);
  useEffect(()=>{
    if(isNative())return;
    const controller=new AbortController();
    void fetch('/api/v1/oauth/status',{signal:controller.signal}).then(r=>r.ok?r.json():false).then(enabled=>setSso(enabled===true)).catch(()=>{});
    return ()=>controller.abort();
  },[]);
  const [remember,setRemember]=useState(false);
  const [session,setSession]=useState<ServerConnection|null>(null);const [loading,setLoading]=useState(true);const [error,setError]=useState('');
  const [address,setAddress]=useState('');const [username,setUsername]=useState('');const [password,setPassword]=useState('');const router=useRouter();
  useEffect(()=>{let active=true;try{const p=JSON.parse(localStorage.getItem('meetily-server-login-profile-v1')||'{}');setAddress(isNative()?p.address||'':location.origin);setUsername(p.username||'');}catch{}
    void serverApi.status().then(s=>{if(active)setSession(s);}).catch(e=>{if(active)setError(String(e));}).finally(()=>{if(active)setLoading(false);});return()=>{active=false;};
  },[]);
  async function login(event:FormEvent,browser=false){event.preventDefault();setError('');setLoading(true);const secret=password;setPassword('');try{const s=browser?await serverConnection.browser(address,remember):await serverApi.login(address,username,secret,remember);setSession(s);try{localStorage.setItem('meetily-server-login-profile-v1',JSON.stringify({address:s.address,username:s.user.username}));}catch{}}catch(e){setError(String(e));}finally{setLoading(false);}}
  if(session)return <EnterLibrary session={session}/>;
  return <main className="flex h-screen items-center justify-center bg-af-panel p-6 text-af-text"><form onSubmit={login} className="w-full max-w-md space-y-4 rounded-2xl border border-af-border p-8">
    <h1 className="text-2xl font-semibold">Meetily Ultra Server</h1><p className="text-sm text-af-text-3">Sign in to your private meeting library.</p>
    {error&&<p role="alert">{error}</p>}
    <label className="block" htmlFor="remote-address">Server address</label><input id="remote-address" type="url" className={field} value={address} onChange={e=>setAddress(e.target.value)} readOnly={!isNative()} required disabled={loading}/>
    <label className="block" htmlFor="remote-user">Username</label><input id="remote-user" autoComplete="username" className={field} value={username} onChange={e=>setUsername(e.target.value)} required disabled={loading}/>
    <label className="block" htmlFor="remote-password">Password</label><input id="remote-password" type="password" autoComplete="current-password" className={field} value={password} onChange={e=>setPassword(e.target.value)} required disabled={loading}/>
    {isNative()&&<label className="flex gap-2 text-sm"><input type="checkbox" checked={remember} onChange={e=>setRemember(e.target.checked)}/>Remember login on this device</label>}<button className={button} disabled={loading}>{loading?'Checking connection…':'Sign in'}</button>
    {isNative()?<button type="button" className={button} disabled={loading||!address} onClick={e=>login(e,true)}>Sign in with browser (SSO)</button>:sso&&<a className={button} href="/api/v1/oauth/start">Sign in with SSO</a>}
    {isNative()&&<button className={button} type="button" onClick={()=>void activateLocal().then(()=>router.push('/')).catch(e=>setError(String(e)))}>Use Local</button>}
  </form></main>;
}

function EnterLibrary({session}:{session:ServerConnection}){
 const router=useRouter();const [error,setError]=useState('');
 useEffect(()=>{void activateServer(session).then(()=>router.replace('/meetings')).catch(e=>setError(String(e)));},[session,router]);
 return <main className="grid h-screen place-items-center" role="status">{error||'Opening your meeting library…'}</main>;
}
