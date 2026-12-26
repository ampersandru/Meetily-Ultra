'use client';
import {AccountPreferenceStatus} from '@/components/server/AccountPreferenceStatus';
import {Suspense,useCallback,useEffect,useState,type ReactNode} from 'react';
import {useRouter,usePathname} from 'next/navigation';
import {Toaster} from 'sonner';
import Sidebar from '@/components/Sidebar';
import MainContent from '@/components/MainContent';
import {OllamaDownloadProvider} from '@/contexts/OllamaDownloadContext';
import {OnboardingProvider} from '@/contexts/OnboardingContext';
import {OptionalModelDownloadsProvider} from '@/contexts/OptionalModelDownloadsContext';
import {RecordingPostProcessingProvider} from '@/contexts/RecordingPostProcessingProvider';
import {SidebarProvider} from '@/components/Sidebar/SidebarProvider';
import {RecordingStateProvider} from '@/contexts/RecordingStateContext';
import {TranscriptProvider} from '@/contexts/TranscriptContext';
import {ConfigProvider} from '@/contexts/ConfigContext';
import {WorkspaceProvider} from '@/contexts/WorkspaceContext';
import {ImportDialogProvider} from '@/contexts/ImportDialogContext';
import {TooltipProvider} from '@/components/ui/tooltip';
import {GroupEditorHost} from '@/components/groups/GroupEditor';
import {THEME_BOOT_SCRIPT,useAppTheme,themeInfo} from '@/lib/app-theme';
import GlobalSearchDialog from '@/components/GlobalSearchDialog';
import {connectionScope,isNative,serverApi} from '@/lib/server-api';
import {LIBRARY_CHANGED,librarySession,restoreLibrary,setLibrarySession} from '@/lib/library-session';
import {ServerApp} from './ServerApp';
import {BrowserRecorder} from './BrowserRecorder';
import {ServerSettings} from './ServerSettings';
import {ServerTools} from './ServerTools';
import {ServerMeetingStatus} from './ServerMeetingStatus';

/** Uses the real desktop rail, pages and providers, backed by the API transport. */
export function SharedServerLayout({children}:{children:ReactNode}){
 const path=usePathname();const router=useRouter();const [ready,setReady]=useState(false);const [scope,setScope]=useState('');const [error,setError]=useState('');const [theme]=useAppTheme();
 // A library change already carries the authoritative in-memory state.
 // Restoring on logout leaves authenticated children mounted during the HTTP round trip.
 const sync=useCallback(()=>{
   const session=librarySession();
   setScope(session?connectionScope(session):'');
   setReady(true);
   setError('');
 },[]);
 const load=useCallback(async()=>{
   try {
     if(!librarySession())await restoreLibrary();
     sync();
   }catch(e){setError(String(e));setReady(true);}
 },[sync]);
 useEffect(()=>{
   window.addEventListener(LIBRARY_CHANGED,sync);
   void load();
   return()=>window.removeEventListener(LIBRARY_CHANGED,sync);
 },[load,sync]);
 useEffect(()=>{
   if(!scope)return;
   const check=()=>{
     const current=librarySession();
     if(!current)return;
     void serverApi.status().then(s=>{
       if(current!==librarySession())return;
       if(!s||connectionScope(s)!==scope){
         setLibrarySession(null,false);
         router.replace('/server');
       }
     }).catch(()=>{});
   };
   const timer=setInterval(check,30000);
   return()=>clearInterval(timer);
 },[scope,router]);
 const login=!scope||!librarySession()||path==='/server';
 return <html lang="en" data-theme={theme} className={themeInfo(theme).dark?"dark":""} suppressHydrationWarning><head><script dangerouslySetInnerHTML={{__html:THEME_BOOT_SCRIPT}}/></head><body className="font-sans antialiased">{!ready?<main className="grid h-screen place-items-center">Connecting to your library…</main>:error?<main role="alert" className="p-8">{error}<button onClick={()=>void load()}>Retry connection</button></main>:login?<ServerApp/>:<RecordingStateProvider key={scope}><TranscriptProvider><ConfigProvider><OllamaDownloadProvider><OnboardingProvider><OptionalModelDownloadsProvider><WorkspaceProvider><SidebarProvider><TooltipProvider><RecordingPostProcessingProvider><ImportDialogProvider onOpen={()=>router.push('/server/transfers')}><GlobalSearchDialog/><div className="flex h-screen min-h-0 min-w-0 overflow-hidden"><Sidebar/>{!isNative()&&<div hidden={path!=='/'} className="fixed bottom-0 right-0 top-0 z-40" style={{left:'var(--af-sidebar-width,16rem)'}}><BrowserRecorder/></div>}<MainContent><AccountPreferenceStatus/>{path==='/settings'?<Suspense fallback={null}><ServerSettings/></Suspense>:path==='/server/transfers'?<ServerTools tab="transfers"/>:path==='/server/trash'?<ServerTools tab="trash"/>:path==='/'&&!isNative()?null:children}<Suspense fallback={null}><ServerMeetingStatus/></Suspense></MainContent><GroupEditorHost/></div></ImportDialogProvider></RecordingPostProcessingProvider></TooltipProvider></SidebarProvider></WorkspaceProvider></OptionalModelDownloadsProvider></OnboardingProvider></OllamaDownloadProvider></ConfigProvider></TranscriptProvider></RecordingStateProvider>}<Toaster theme={themeInfo(theme).dark?"dark":"light"} position="top-center" closeButton/></body></html>;
}
