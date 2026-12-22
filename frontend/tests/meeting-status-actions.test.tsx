import React from 'react';import {test,expect} from 'bun:test';import {act,create} from 'react-test-renderer';import {ServerProcessingDetails} from '../src/components/server/ServerProcessingDetails';
test('meeting status renders sizes, runs each action with the latest revision and preserves restore history',async()=>{
 const calls:any[]=[];const snapshot={totalBytes:40213449,breakdown:{audio:40000000,attachments:213449},files:[{id:'audio',name:'audio.ogg',kind:'audio',bytes:40000000}],sizeNote:'Logical size',actions:[{kind:'compress',label:'Compress Audio',state:'done',hasSavedResult:true},{kind:'title',label:'AI title',state:'not_run',hasSavedResult:false},{kind:'summary',label:'Summarize',state:'done',hasSavedResult:true,jobId:'summary-job'}]};
 const request:any=async(path:string,method='GET',body?:any)=>{calls.push([path,method,body]);if(path.endsWith('/jobs')&&method==='POST')snapshot.actions[2].state='running';if(path.endsWith('/status'))return snapshot;if(path.endsWith('/revisions'))return [{revision:2}];if(path==='api/v1/model-settings')return {providers:[]};if(path==='api/v1/meetings/m')return {revision:7};return {};};
 let view:any;try{await act(async()=>{view=create(<ServerProcessingDetails request={request} meetingId="m" revision={1} onReload={()=>{}}/>);});expect(JSON.stringify(view.toJSON())).toContain('40.21 MB');
 const rows=()=>view.root.findAllByType('li');expect(rows()).toHaveLength(3);
 await act(async()=>rows()[0].findAllByType('button')[0].props.onClick());expect(calls).toContainEqual(['api/v1/meetings/m/compress','POST',undefined]);
 await act(async()=>rows()[1].findByType('button').props.onClick());expect(calls).toContainEqual(['api/v1/meetings/m/jobs','POST',{kind:'title',revision:7}]);
 expect(rows()[2].findAllByType('button')[0].props.disabled).toBe(true);await act(async()=>rows()[2].findAllByType('button')[1].props.onClick());expect(calls).toContainEqual(['api/v1/jobs/summary-job/cancel','POST',undefined]);expect(JSON.stringify(view.toJSON())).toContain('Restore');
 }finally{if(view)await act(async()=>view.unmount());}
});
