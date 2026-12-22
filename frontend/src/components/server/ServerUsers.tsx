'use client';
import {useEffect,useState,type FormEvent} from 'react';
import type {ServerRequest} from './ServerModels';
type User={id:string;username:string;role:string;disabled:boolean};
const field='mt-2 block w-full rounded-xl border border-af-border bg-af-panel p-2.5';
const button='rounded-lg border border-af-border px-3 py-2 disabled:opacity-50';
const GIB=1024**3;
export function ServerUsers({request}:{request:ServerRequest}){
 const[users,setUsers]=useState<User[]>([]),[selected,setSelected]=useState<User|null>(null),[creating,setCreating]=useState(false),[name,setName]=useState(''),[password,setPassword]=useState(''),[role,setRole]=useState('member'),[quota,setQuota]=useState(''),[required,setRequired]=useState(false),[error,setError]=useState(''),[busy,setBusy]=useState(false),[ready,setReady]=useState(false);
 const load=()=>request<User[]>('api/v1/users').then(setUsers);
 useEffect(()=>{let current=true;setSelected(null);setCreating(false);setPassword('');setUsers([]);void request<User[]>('api/v1/users').then(v=>{if(current)setUsers(v);}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[request]);
 useEffect(()=>{let current=true;setReady(false);if(selected)void request<any>(`api/v1/users/${selected.id}/storage-policy`).then(p=>{if(current){setQuota(String(p.quota_bytes/GIB));setRequired(!!p.require_compression);setReady(true);}}).catch(e=>{if(current)setError(String(e));});return()=>{current=false;};},[request,selected?.id]);
 function close(){setSelected(null);setCreating(false);setPassword('');}
 async function save(e:FormEvent){e.preventDefault();setBusy(true);setError('');try{
  const bytes=quota.trim()?Math.round(Number(quota)*GIB):null;
  if(bytes!==null&&(!Number.isFinite(bytes)||bytes<0||bytes>102400*GIB))throw new Error('Enter a quota from 0 to 102400 GiB.');
  if(creating){await request<User>('api/v1/users','POST',{username:name,password,role,quota_bytes:bytes,require_compression:required});}
  else if(selected){await request(`api/v1/users/${selected.id}/storage-policy`,'PUT',{quota_bytes:bytes,require_compression:required});await request(`api/v1/users/${selected.id}/role`,'PUT',{role});if(password)await request(`api/v1/users/${selected.id}/password`,'POST',{password});}
  await load();close();
 }catch(e){setError(String(e));}finally{setBusy(false);}}
 async function remove(){if(!selected||!window.confirm(`Delete ${selected.username}? Login access will be removed and sessions revoked. Their library files remain on the server for recovery; the username stays reserved.`))return;setBusy(true);setError('');try{await request(`api/v1/users/${selected.id}`,'DELETE');await load();close();}catch(e){setError(String(e));}finally{setBusy(false);}}
 const editor=<form onSubmit={e=>void save(e)} className="space-y-4 rounded-xl border border-af-border p-4">
  <div className="flex items-center justify-between gap-3"><h3>{creating?'Create User':`Edit ${selected?.username}`}</h3>{selected&&!creating&&<button type="button" className="text-sm text-red-600 hover:underline disabled:opacity-50" disabled={busy} onClick={()=>void remove()}>Delete</button>}</div>
  <label className="block">Username<input className={field} aria-label="Username" value={name} disabled={!creating||busy} onChange={e=>setName(e.target.value)} required/></label>
  <label className="block">{creating?'Password':'Reset password (blank keeps current)'}<input className={field} aria-label="User password" type="password" autoComplete="new-password" value={password} disabled={busy} onChange={e=>setPassword(e.target.value)} required={creating} minLength={12}/></label>
  <label className="block">Role<select aria-label="User role" className={field} disabled={busy} value={role} onChange={e=>setRole(e.target.value)}><option value="member">Member</option><option value="admin">Admin</option></select></label>
  <label className="block">Max storage (GiB; blank uses server default)<input aria-label="User quota GiB" className={field} disabled={busy||!creating&&!ready} type="number" min="0" max="102400" step="any" value={quota} onChange={e=>setQuota(e.target.value)}/></label>
  <label className="flex gap-2"><input type="checkbox" disabled={busy||!creating&&!ready} checked={required} onChange={e=>setRequired(e.target.checked)}/>Require automatic audio compression</label>
  {!creating&&<p className="text-xs text-af-text-3">Password resets revoke existing sessions. Lowering storage quota blocks new reservations without deleting existing files. Blank quota restores the server default.</p>}
  <div className="flex gap-3 border-t border-af-border pt-4"><button className={button} disabled={busy||!creating&&!ready} type="submit">{creating?'Create user':'Save'}</button><button type="button" disabled={busy} className={button} onClick={close}>Cancel</button></div>
 </form>;
 return <section className="space-y-4"><div className="flex items-center justify-between"><button className={button} disabled={busy} onClick={()=>{setCreating(true);setSelected(null);setName('');setPassword('');setRole('member');setQuota('');setRequired(false);setError('');}}>Create User</button><h2 className="font-medium">Server users</h2></div>{error&&<p role="alert">{error}</p>}{creating&&editor}<ul className="space-y-3">{users.map(u=><li key={u.id} className="space-y-3"><button disabled={busy} className="w-full rounded-xl border border-af-border p-3 text-left" onClick={()=>{setSelected(u);setCreating(false);setRole(u.role);setName(u.username);setPassword('');setError('');}}>{u.username} · {u.role}{u.disabled?' · disabled':''}</button>{selected?.id===u.id&&!creating&&editor}</li>)}</ul></section>;
}
