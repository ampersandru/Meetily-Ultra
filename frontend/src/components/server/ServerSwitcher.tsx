'use client';
import {useEffect,useState} from 'react';
import {useRouter} from 'next/navigation';
import {serverConnection,type ServerConnection} from '@/lib/server-connection';
import {useRecordingState} from '@/contexts/RecordingStateContext';
export function ServerSwitcher(){
  const [connection,setConnection]=useState<ServerConnection|null>(null);const [error,setError]=useState('');const router=useRouter();const {isRecording}=useRecordingState();
  useEffect(()=>{let active=true;const load=()=>{void serverConnection.status().then(s=>{if(active){setConnection(s);setError('');}}).catch(()=>{if(active)setError('Server unavailable');});};load();const interval=setInterval(load,30000);return()=>{active=false;clearInterval(interval);};},[]);
  return <button title={isRecording?'Finish recording before switching libraries':'Switch between this computer and your server library'} type="button" disabled={isRecording} className="mb-2 block w-full truncate rounded-lg border border-af-border px-2 py-2 text-left text-xs text-af-text-2 disabled:opacity-50" onClick={()=>router.push('/server')}><span className="block">Local · This computer</span><span className="block truncate text-af-text-3">{error|| (connection?`Server available · ${connection.user.username}`:'Connect to Meetily Server')}</span></button>;
}
