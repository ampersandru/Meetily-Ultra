 'use client';
import {ServerAutomationSettings} from './ServerAutomationSettings';
import {useEffect,useState} from 'react';
import {invoke} from '@/lib/desktop-api';
export function ServerIndexSettings(){
 const [stats,setStats]=useState<any>(null);const [error,setError]=useState('');
 useEffect(()=>{let active=true;const poll=()=>void invoke('get_embedding_index_stats').then(s=>{if(active)setStats(s);}).catch(e=>{if(active)setError(String(e));});poll();const timer=setInterval(poll,5000);return()=>{active=false;clearInterval(timer);};},[]);
 return <><ServerAutomationSettings/><section className="space-y-3 rounded-xl border border-af-border p-5"><h2 className="font-medium">Server indexing</h2><p className="text-sm text-af-text-3">Meeting indexing runs with the server embedding model. Open a meeting’s index details to queue or inspect its index. Server AI models are managed by an administrator.</p>{error&&<p role="alert">{error}</p>}{stats&&<p>{stats.activeModelId||'No embedding model configured'} · {stats.indexedMeetings} / {stats.totalMeetings} meetings indexed</p>}</section></>;
}
