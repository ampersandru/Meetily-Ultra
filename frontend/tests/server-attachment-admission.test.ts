import {test,expect,mock} from 'bun:test';
import {serverApi} from '../src/lib/server-api';
test('a verified duplicate retries finalization admission without resending its bytes',async()=>{
 const original=serverApi.request,chunk=serverApi.chunk;const calls:string[]=[];
 serverApi.request=(async(_s,path)=>{calls.push(path);return {id:'asset',complete:true,offset:4,size:4};}) as typeof original;
 serverApi.chunk=mock(async()=>{throw new Error('Verified bytes must not be resent');});
 try{await serverApi.attach({address:'https://synthetic.test',user:{id:'owner'}} as any,'groups','group',new File(['text'],'report.csv'),()=>{});expect(calls).toEqual(['api/v1/groups/group/assets','api/v1/assets/asset/finalize']);expect(serverApi.chunk).not.toHaveBeenCalled();}
 finally{serverApi.request=original;serverApi.chunk=chunk;}
});
