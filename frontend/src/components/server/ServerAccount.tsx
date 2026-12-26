'use client';

import {useEffect, useState, type FormEvent} from 'react';
import {useRouter} from 'next/navigation';
import {serverApi, isNative} from '@/lib/server-api';
import {activateLocal, setLibrarySession} from '@/lib/library-session';
import type {ServerConnection, ServerUser} from '@/lib/server-connection';
import type {ServerRequest} from './ServerModels';
import {ServerPassword} from './ServerPassword';
import {ServerStorageUsage} from './ServerStorageUsage';

const field = 'mt-2 block w-full rounded-xl border border-af-border bg-af-panel p-2.5';
const button = 'rounded-lg border border-af-border px-3 py-2 disabled:opacity-50';
const route = 'api/v1/admin/oauth';
const labels = {
  origin: 'Public Meetily URL',
  client_id: 'Client ID',
  authorize: 'Authorization endpoint',
  token: 'Token endpoint',
  userinfo: 'UserInfo endpoint',
};
type Provider = Record<keyof typeof labels, string>;
type Settings = {enabled:boolean; revision:string; file:boolean; provider?:Provider & {subjects:Record<string,string>}};
type Mapping = {subject:string; user:string};

export function ServerAccount({request,session}:{request:ServerRequest;session:ServerConnection}) {
  const router = useRouter();
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState('');
  async function logout(passwordChanged=false) {
    setBusy(true);
    setError('');
    try {
      if (!passwordChanged || isNative()) await serverApi.logout();
      try {
        if (isNative()) await activateLocal();
      } finally {
        setLibrarySession(null,false);
        router.replace('/server');
      }
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  return <div className="space-y-6 text-sm">
    <section className="space-y-3 rounded-xl border border-af-border p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div><h3 className="font-medium">{session.user.username} · {session.user.role}</h3>
          <p className="break-all text-af-text-3">{session.address}</p></div>
        <button type="button" className={button} disabled={busy} onClick={()=>void logout()}>Sign out</button>
      </div>
      <p className="text-af-text-3">Signing out ends this Meetily session. Your identity provider may still be signed in.</p>
      {error && <p role="alert">{error}</p>}
      <ServerPassword request={request} onChanged={()=>void logout(true)}/>
    </section>
    {session.user.role==='admin' && <OAuthEditor request={request} address={session.address}/>}
    <ServerStorageUsage request={request}/>
  </div>;
}

export function OAuthEditor({request,address}:{request:ServerRequest;address:string}) {
  const [saved,setSaved]=useState<Settings>();
  const [enabled,setEnabled]=useState(false);
  const [fields,setFields]=useState<Provider>({origin:'',client_id:'',authorize:'',token:'',userinfo:''});
  const [secret,setSecret]=useState('');
  const [links,setLinks]=useState<Mapping[]>([]);
  const [users,setUsers]=useState<ServerUser[]>([]);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  function populate(data:Settings) {
    setSaved(data);
    setEnabled(data.enabled);
    setSecret('');
    const p=data.provider;
    setFields({origin:p?.origin??new URL(address).origin,client_id:p?.client_id??'',authorize:p?.authorize??'',token:p?.token??'',userinfo:p?.userinfo??''});
    setLinks(Object.entries(p?.subjects??{}).map(([subject,user])=>({subject,user})));
  }
  useEffect(()=>{
    let live=true;
    Promise.all([request<Settings>(route),request<ServerUser[]>('api/v1/users')])
      .then(([data,list])=>{if(live){populate(data);setUsers(list.filter(u=>!u.disabled));}})
      .catch(e=>{if(live)setError(String(e));});
    return ()=>{live=false;};
  },[request,address]);
  const needSecret=saved?.file||!saved?.provider||(['client_id','authorize','token','userinfo'] as const).some(k=>fields[k]!==saved.provider?.[k]);
  async function save(event:FormEvent) {
    event.preventDefault();
    if(!saved)return;
    setNotice('');setError('');
    const subjects=Object.fromEntries(links.map(l=>[l.subject.trim(),l.user]));
    if(enabled&&(!links.length||Object.keys(subjects).length!==links.length||links.some(l=>!l.subject.trim()||!users.some(u=>u.id===l.user)))) {
      setError('Link each unique provider subject to an active Meetily account.');return;
    }
    if(!enabled&&saved.enabled&&!window.confirm('Disable single sign-on and remove the saved provider and account links? Password sign-in stays available.'))return;
    setBusy(true);
    try {
      const provider=enabled?{...fields,origin:fields.origin.replace(/\/+$/,''),client_secret:secret,subjects}:null;
      populate(await request<Settings>(route,'PUT',{revision:saved.revision,enabled,provider}));
      setNotice('OAuth settings saved for this server.');
    } catch(e){setError(String(e));}
    finally{setBusy(false);setSecret('');}
  }
  return <form onSubmit={save} onChange={()=>setNotice('')} className="space-y-4 rounded-xl border border-af-border p-5">
    <h3 className="font-medium">OAuth single sign-on</h3>
    <p className="text-af-text-3">Configure one provider for all users on this server. Password sign-in stays available.</p>
    {saved?.file&&<p>Saving overrides the mounted configuration. Enter the secret again to store it in the server database.</p>}
    {saved&&<fieldset disabled={busy} className="space-y-4">
      <label className="flex gap-2"><input type="checkbox" checked={enabled} onChange={e=>setEnabled(e.target.checked)}/>Enable single sign-on</label>
      {enabled&&<>
        <div className="grid gap-4 sm:grid-cols-2">
          {(Object.keys(labels) as (keyof Provider)[]).map(key=><label key={key}>{labels[key]}
            <input required className={field} type={key==='client_id'?'text':'url'} value={fields[key]} onChange={e=>setFields({...fields,[key]:e.target.value})}/>
          </label>)}
          <label>Client secret<input className={field} type="password" autoComplete="new-password" required={needSecret} value={secret} placeholder={needSecret?'Required':'Leave blank to keep saved secret'} onChange={e=>setSecret(e.target.value)}/></label>
        </div>
        <p className="break-all text-af-text-3">Register this callback URL with your provider using S256 PKCE and client_secret_basic.<br/><code>{fields.origin.replace(/\/+$/,'')}/api/v1/oauth/callback</code></p>
        <h4 className="font-medium">Linked accounts</h4>
        <p className="text-af-text-3">Enter each user’s exact subject (sub) from this provider. Verify every link when switching providers.</p>
        {links.map((link,i)=><div key={i} className="flex flex-wrap items-end gap-3">
          <label className="flex-1">Provider subject<input className={field} required value={link.subject} onChange={e=>setLinks(links.map((l,n)=>n===i?{...l,subject:e.target.value}:l))}/></label>
          <label className="flex-1">Meetily account<select className={field} required value={link.user} onChange={e=>setLinks(links.map((l,n)=>n===i?{...l,user:e.target.value}:l))}>
            <option value="">Choose account</option>{users.map(u=><option key={u.id} value={u.id}>{u.username}</option>)}
          </select></label>
          <button type="button" className={button} onClick={()=>setLinks(links.filter((_,n)=>n!==i))}>Remove</button>
        </div>)}
        <button type="button" className={button} onClick={()=>setLinks([...links,{subject:'',user:''}])}>Link account</button>
      </>}
      <div className="flex gap-3"><button className={button} disabled={!enabled&&!saved.enabled}>Save OAuth settings</button>
        <button type="button" className={button} onClick={()=>{populate(saved);setError('');setNotice('');}}>Cancel</button></div>
    </fieldset>}
    {notice&&<p role="status">{notice}</p>}{error&&<p role="alert">{error}</p>}
  </form>;
}
