'use client';
import {useEffect,useState} from 'react';
import {useRouter} from 'next/navigation';
import {serverApi,isNative} from '@/lib/server-api';
import {type ServerConnection} from '@/lib/server-connection';
import {activateLocal,activateServer,librarySession} from '@/lib/library-session';
import {useRecordingState} from '@/contexts/RecordingStateContext';
export function ServerSwitcher(){
 const [connection,setConnection]=useState<ServerConnection|null>(librarySession());const [error,setError]=useState('');const [open,setOpen]=useState(false);const router=useRouter();const {isRecording}=useRecordingState();const remote=!!librarySession();
 useEffect(()=>{let active=true;const load=()=>void serverApi.status().then(s=>{if(active){setConnection(s);setError('');}}).catch(()=>{if(active)setError('Server unavailable');});load();const timer=setInterval(load,30000);return()=>{active=false;clearInterval(timer);};},[]);
 const choose=async(server:boolean)=>{try{setError('');if(server){if(!connection){router.push('/server');return;}await activateServer(connection);}else await activateLocal();setOpen(false);router.push('/meetings');}catch(e){setError(String(e));}};
 return <div className="relative mb-2"><button title="Choose your meeting library" type="button" disabled={isRecording} className="block w-full truncate rounded-lg border border-af-border px-2 py-2 text-left text-xs text-af-text-2 disabled:opacity-50" onClick={()=>setOpen(v=>!v)}><span className="block">{remote?'Server':'Local'} · {remote?connection?.user.username:'This computer'}</span><span className="block truncate text-af-text-3">{error||(remote?connection?.address:connection?'Server connected':'Connect to Meetily Server')}</span></button>{open&&<div className="absolute bottom-full left-0 z-50 mb-2 w-full min-w-48 space-y-1 rounded-xl border border-af-border bg-af-panel p-2 shadow-xl">{isNative()&&<button className="block w-full rounded p-2 text-left text-sm hover:bg-af-hover" onClick={()=>void choose(false)}>Local · This computer</button>}<button className="block w-full rounded p-2 text-left text-sm hover:bg-af-hover" onClick={()=>void choose(true)}>Server · {connection?.user.username??'Sign in'}</button>{remote&&<><button className="block w-full rounded p-2 text-left text-sm hover:bg-af-hover" onClick={()=>{setOpen(false);router.push('/server/transfers');}}>Transfers & offline</button><button className="block w-full rounded p-2 text-left text-sm hover:bg-af-hover" onClick={()=>{setOpen(false);router.push('/server/trash');}}>Trash</button></>}</div>}</div>;
}
