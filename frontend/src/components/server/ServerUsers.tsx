'use client';
import {useEffect,useState} from 'react';
import type {ServerRequest} from './ServerModels';
import {Button} from '@/components/ui/button';
import {Input} from '@/components/ui/input';
export function ServerUsers({request}:{request:ServerRequest}){
 const [users,setUsers]=useState<Array<{id:string;username:string;role:string;disabled:boolean}>>([]);const [username,setUsername]=useState('');const [password,setPassword]=useState('');const [error,setError]=useState('');
 useEffect(()=>{void request<typeof users>('api/v1/users').then(setUsers).catch(e=>setError(String(e)));},[request]);
 return <section className="space-y-3 rounded-xl border border-af-border p-5"><h2 className="font-medium">Server users</h2>{error&&<p role="alert">{error}</p>}{users.map(u=><p key={u.id}>{u.username} · {u.role}{u.disabled?' · disabled':''}</p>)}<form className="flex flex-wrap gap-2" onSubmit={e=>{e.preventDefault();const secret=password;setPassword('');void request<typeof users[0]>('api/v1/users','POST',{username,password:secret,role:'member'}).then(u=>{setUsers(v=>[...v,u]);setUsername('');}).catch(e=>setError(String(e)));}}><Input aria-label="New username" value={username} onChange={e=>setUsername(e.target.value)} required/><Input aria-label="New user password" type="password" autoComplete="new-password" value={password} onChange={e=>setPassword(e.target.value)} required/><Button type="submit">Create member</Button></form></section>;
}
