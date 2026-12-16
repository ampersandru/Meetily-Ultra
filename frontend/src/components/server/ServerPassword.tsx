'use client';
import {useState,type FormEvent} from 'react';
import type {ServerRequest} from './ServerModels';
export function ServerPassword({request,onChanged}:{request:ServerRequest;onChanged:()=>void}){
 const [old,setOld]=useState('');const [password,setPassword]=useState('');const [error,setError]=useState('');const [busy,setBusy]=useState(false);
 async function save(event:FormEvent){event.preventDefault();const current_password=old;const secret=password;setOld('');setPassword('');setBusy(true);setError('');try{await request('api/v1/me/password','POST',{current_password,password:secret});onChanged();}catch(e){setError(String(e));}finally{setBusy(false);}}
 return <form onSubmit={save} className="space-y-3 border-t border-af-border pt-4"><h3 className="font-medium">Change your password</h3>{error&&<p role="alert">{error}</p>}<input aria-label="Current server password" className="rounded border border-af-border bg-af-panel p-2" type="password" autoComplete="current-password" value={old} onChange={e=>setOld(e.target.value)} required placeholder="Current password"/><input aria-label="New server password" className="ml-2 rounded border border-af-border bg-af-panel p-2" type="password" autoComplete="new-password" value={password} onChange={e=>setPassword(e.target.value)} minLength={12} required placeholder="New password"/><button disabled={busy} className="ml-2 rounded border border-af-border p-2">Change password & sign out</button></form>;
}
