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
 expect(view.root.findByType('h1').props.children).toBe('Remote AI');
 await act(async()=>view.root.findAllByType('button').find((b:any)=>b.props.children==='Summaries & Ask AI').props.onClick());
 expect(navigations.at(-1)).toBe('/settings?section=summaries');
 const links=view.root.findAllByType('a').filter((a:any)=>a.props.children==='Manage Remote AI endpoints');expect(links).toHaveLength(2);
 await act(async()=>{links[1].props.onClick();view.update(<ServerSettings/>);});
 expect(view.root.findByType('h1').props.children).toBe('Remote AI');
 }finally{if(view)await act(async()=>view.unmount());serverApi.request=original;setLibrarySession(null,false);}
});
