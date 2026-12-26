import React from 'react';
import {test,expect,mock} from 'bun:test';
import {act,create} from 'react-test-renderer';
import {setLibrarySession} from '../src/lib/library-session';
import {serverApi} from '../src/lib/server-api';
let params=new URLSearchParams('section=remote');const navigations:string[]=[];
const router={replace:(url:string)=>{navigations.push(url);params=new URL(url,'https://server.test').searchParams;}};
mock.module('next/navigation',()=>({useRouter:()=>router,useSearchParams:()=>params,usePathname:()=>'/settings'}));
mock.module('next/link',()=>({default:({href,children,...props}:any)=><a {...props} href={href} onClick={()=>router.replace(href)}>{children}</a>}));
const {ServerSettings}=await import('../src/components/server/ServerSettings');
test('Remote AI management links remain usable after navigating away from Remote AI',async()=>{
 const original=serverApi.request;
 setLibrarySession({address:'https://server.test/',user:{id:'admin',username:'admin',role:'admin',disabled:false},capabilities:{api_version:1,library_scope:'private',features:{multi_user:true,user_admin:true,remote_library:true,uploads:true,remote_transcription:true}},expires_at:0},true);
 serverApi.request=mock(async(_session:any,path:string)=>path==='api/v1/model-settings'?{providers:[]}:[]) as any;
 let view:any;try{
 await act(async()=>{view=create(<ServerSettings/>);});
 expect(view.root.findByType('h1').props.children).toBe('AI endpoints');
 await act(async()=>view.root.findAllByType('button').find((b:any)=>b.props.children==='Summaries & Ask AI').props.onClick());
 expect(navigations.at(-1)).toBe('/settings?section=summaries');
 const links=view.root.findAllByType('a').filter((a:any)=>a.props.children==='Manage AI endpoints');expect(links).toHaveLength(2);
 await act(async()=>{links[1].props.onClick();view.update(<ServerSettings/>);});
 expect(view.root.findByType('h1').props.children).toBe('AI endpoints');
 }finally{if(view)await act(async()=>view.unmount());serverApi.request=original;setLibrarySession(null,false);}
});

test('sign-out removes Account before navigation and ignores a late session restore',async()=>{
 const {librarySession,restoreLibrary}=await import('../src/lib/library-session');
 const original={request:serverApi.request,logout:serverApi.logout,status:serverApi.status};
 const session:any={address:'https://server.test/',user:{id:'alice',username:'alice',role:'member',disabled:false},capabilities:{},expires_at:0};
 params=new URLSearchParams('section=account');
 let resolveStatus!:(value:any)=>void;
 serverApi.status=()=>new Promise(resolve=>{resolveStatus=resolve;});
 serverApi.request=mock(async()=>({reserved_bytes:0,uploaded_bytes:0,pending_bytes:0,trashed_bytes:0,quota_bytes:100})) as any;
 serverApi.logout=mock(async()=>{});
 let view:any;
 try {
   setLibrarySession(session,true);
   await act(async()=>{view=create(<ServerSettings/>);});
   const pending=restoreLibrary();
   await act(async()=>{
     await view.root.findAllByType('button').find((b:any)=>b.props.children==='Sign out').props.onClick();
     // React may render the settings tree once more before the route is replaced.
     view.update(<ServerSettings/>);
   });
   expect(view.toJSON()).toBeNull();
   expect(navigations.at(-1)).toBe('/server');
   resolveStatus(session);
   expect(await pending).toBeNull();
   expect(librarySession()).toBeNull();
 } finally {
   if(view)await act(async()=>view.unmount());
   Object.assign(serverApi,original);
   setLibrarySession(null,false);
 }
});
