import React from 'react';
import {act,create} from 'react-test-renderer';
import {mock,test,expect} from 'bun:test';

const replace=mock(()=>{});
const logout=mock(async()=>{});
const local=mock(async()=>{});
const clear=mock(()=>{});
let native=false;
mock.module('next/navigation',()=>({useRouter:()=>({replace})}));
mock.module('@/lib/server-api',()=>({isNative:()=>native,serverApi:{logout}}));
mock.module('@/lib/library-session',()=>({activateLocal:local,setLibrarySession:clear}));
mock.module('../src/components/server/ServerStorageUsage',()=>({ServerStorageUsage:()=>null}));
const {ServerAccount}=await import('../src/components/server/ServerAccount');

test('members can sign out of browser and desktop without requesting admin settings',async()=>{
  const request=mock(async()=>{});
  for(native of [false,true]){
    let view:any;
    await act(async()=>{view=create(<ServerAccount session={{address:'https://meet.example/',user:{username:'alice',role:'member'}} as any} request={request as any}/>);});
    expect(request).not.toHaveBeenCalled();
    await act(async()=>view.root.findAllByType('button').find((b:any)=>b.props.children==='Sign out').props.onClick());
    expect(replace).toHaveBeenCalledWith('/server');
    expect(clear).toHaveBeenCalledWith(null,false);
    await act(async()=>view.unmount());
  }
  expect(logout).toHaveBeenCalledTimes(2);
  expect(local).toHaveBeenCalledTimes(1);
});
test('admin can edit OAuth mapping with blank saved secret',async()=>{
  const settings={revision:'old',enabled:true,file:false,provider:{origin:'https://meet.example',client_id:'client',authorize:'https://id.example/auth',token:'https://id.example/token',userinfo:'https://id.example/info',subjects:{first:'1'}}};
  const request=mock(async(path:string,method?:string,body?:any)=>path.endsWith('/users')?[{id:'1',username:'admin'}]:method==='PUT'?{...body,revision:'next'}:settings);
  let view:any;
  await act(async()=>{view=create(<ServerAccount session={{address:'https://meet.example/',user:{username:'admin',role:'admin'}} as any} request={request as any}/>);});
  const input=view.root.findAllByType('input').find((i:any)=>i.props.value==='first');
  await act(async()=>input.props.onChange({target:{value:'second'}}));
  await act(async()=>view.root.findAllByType('form').at(-1).props.onSubmit({preventDefault(){}}));
  expect(request).toHaveBeenCalledWith('api/v1/admin/oauth','PUT',{revision:'old',enabled:true,provider:{...settings.provider,subjects:{second:'1'},client_secret:''}});
  await act(async()=>view.unmount());
});
