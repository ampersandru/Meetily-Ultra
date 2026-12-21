import {test,expect,mock,beforeEach} from 'bun:test';
const nativeCalls:any[]=[];let native=true;const requests:any[]=[];let remoteJobs:any[]=[];let visualHits:any[]|null=null;let localJobs:any[]=[];let visualVersion=1;let attachmentIndexes:any[]=[];let attachmentAssets:any[]|null=null;
const fixture:any={id:'remote-1',title:'Server meeting',created_at:'2026-12-16',duration_seconds:8,revision:4,group_id:'group-1',content:{transcripts:[{id:'t1',transcript:'Untouched source text',speaker:'You',audio_start_time:1.25,words:[{wordID:'w',text:'Untouched',startTime:1250,endTime:1500}]}],notes:{markdown:'Private server notes'},summary:'Server summary',metadata:{}},assets:[]};
mock.module('@tauri-apps/api/core',()=>({invoke:async(command:string,args:any)=>{nativeCalls.push([command,args]);if(command==='get_background_activity')return localJobs;return 'local-result';},convertFileSrc:(path:string)=>`asset:${path}`}));
mock.module('../src/lib/server-api',()=>({isNative:()=>native,connectionScope:(s:any)=>`${s.address}|${s.user.id}`,notesText:(n:any)=>n.markdown,transcriptText:(t:any)=>t.transcript??t.text,serverApi:{asset:async(_s:any,a:any)=>`blob:fixture-${a.id}`,assetPath:async(s:any,a:any)=>`C:/cache/${a.id}.webm`,request:async(s:any,path:string,method:string,body:any)=>{requests.push([s.user.id,path,method,body]);if(path==='api/v1/capabilities')return {features:{visual_index_version:visualVersion}};if(attachmentAssets&&path.startsWith('api/v1/assets/')){const a=attachmentAssets.find(a=>path===`api/v1/assets/${a.id}`);if(a)return a;if(path.endsWith('/index'))return method==='POST'?{queued:true}:{status:'indexed',chunks:[]};}if(attachmentAssets&&path.startsWith('api/v1/assets?'))return attachmentAssets;if(path==='api/v1/batch/clear')return {};if(path==='api/v1/batch'||path==='api/v1/reindex-all')return {running:false,entries:[]};if(path==='api/v1/assets/video-fixture/index')return {status:'stored',chunks:[]};if(path==='api/v1/index-stats')return {totalMeetings:1,indexedMeetings:0,totalChunks:0,activeModelId:'embeddinggemma2'};if(path==='api/v1/jobs/clear')return {cleared:true};if(path==='api/v1/workspace/preferences/indexing')return {revision:1,data:{semanticSearchEnabled:true,defaultSearchMode:'semantic'}};if(path==='api/v1/workspace/contacts')return [{id:'named',data:{displayName:'Alex'}}];if(path==='api/v1/meetings'||path.startsWith('api/v1/meetings?group='))return {meetings:[fixture],next:null};if(path==='api/v1/groups/group-1')return {id:'group-1',name:'Server group',metadata:{color:'violet'}};if(path==='api/v1/groups')return [{id:'group-1',name:'Server group',metadata:{color:'violet'}}];if(path==='api/v1/attachment-indexes')return attachmentIndexes;if(path==='api/v1/jobs')return remoteJobs;if(path.endsWith('/cancel')&&method==='POST')return {};if(path==='api/v1/model-settings')return {embed:{model:'embeddinggemma2'}};if(path==='api/v1/actions?person=tracy')return [];if(path.endsWith('/jobs')&&method==='POST')return {id:'job-1'};if(path.includes('/frames/'))return {dataUrl:'data:image/png;base64,fixture'};if(path==='api/v1/search'&&visualHits)return visualHits;if(path==='api/v1/search')return [{sourceType:'attachment',meetingId:'',meetingTitle:'Budget.csv',groupId:'group-1',attachmentId:'asset-1',chunkId:'asset-1:0',filename:'Budget.csv',location:'Row 4',snippet:'Quarterly forecast increased'},{sourceType:'transcript',meetingId:'remote-1',meetingTitle:'Server meeting',transcriptId:'t1',audioStartTime:1.25,speaker:'You',timestamp:'2026-12-16',snippet:'Untouched source text'}];if(path==='api/v1/assets?group=group-1')return [{id:'asset-1',name:'fixture.pdf',kind:'attachment',size:12,meeting_id:'remote-1',group_id:'group-1',meeting_title:'Server meeting'},{id:'metadata',key:'metadata.json',name:'metadata.json',kind:'attachment',size:10},{id:'transcripts',key:'transcripts.json',name:'transcripts.json',kind:'attachment',size:10}];if(method==='PUT')return {...fixture,...body};if(path.endsWith('/remote-1'))return structuredClone(fixture);throw new Error('server offline');}}}));
const session:any={address:'https://test-server/',user:{id:'alice'}};
const {setLibrarySession,localCapture}=await import('../src/lib/library-session');
const {invoke}=await import('../src/lib/desktop-api');
beforeEach(()=>{remoteJobs=[];visualHits=null;localJobs=[];visualVersion=1;attachmentIndexes=[];attachmentAssets=null;requests.length=0;nativeCalls.length=0;setLibrarySession(null,false);});
test('desktop rail and groups receive server records through the shared command interface',async()=>{setLibrarySession(session,true);expect((await invoke<any[]>('api_get_meetings'))[0].title).toBe('Server meeting');expect((await invoke<any[]>('api_list_groups'))[0]).toMatchObject({name:'Server group',color:'violet',meetingCount:1});const rows=await invoke<any>('api_get_meeting_transcripts',{meetingId:'remote-1',offset:0,limit:100});expect(rows.transcripts[0]).toMatchObject({text:'Untouched source text',speaker:'You',audio_start_time:1.25});expect(rows.transcripts[0].words).toEqual(fixture.content.transcripts[0].words);expect(nativeCalls).toHaveLength(0);});
test('server failures and unsupported meeting commands never access the local database',async()=>{setLibrarySession(session,true);await expect(invoke('api_get_meeting_metadata',{meetingId:'missing'})).rejects.toThrow('server offline');await expect(invoke('unknown_server_command',{meetingId:'remote-1'})).rejects.toThrow('not available');expect(nativeCalls).toHaveLength(0);});
test('notes edits retain the server revision and account; switching Local restores native storage',async()=>{setLibrarySession(session,true);await invoke('api_get_meeting_notes',{meetingId:'remote-1'});await invoke('api_save_meeting_notes',{meetingId:'remote-1',markdown:'Edited',json:null});expect(requests.at(-1)).toMatchObject(['alice','api/v1/meetings/remote-1','PUT',{revision:4,content:{notes:{markdown:'Edited',json:null}}}]);setLibrarySession(session,false);expect(await invoke<string>('api_get_meetings')).toBe('local-result');expect(nativeCalls[0][0]).toBe('api_get_meetings');});
test('temporary local post-call IDs are restricted to the account that recorded them',async()=>{setLibrarySession(session,true);localCapture('local-call');expect(await invoke<string>('api_get_meeting_metadata',{meetingId:'local-call'})).toBe('local-result');setLibrarySession({...session,user:{id:'bob'}},true);await expect(invoke('api_get_meeting_metadata',{meetingId:'local-call'})).rejects.toThrow('server offline');expect(nativeCalls).toHaveLength(1);});

test('shared attachments panel lists server group files without reading native paths',async()=>{setLibrarySession(session,true);const rows=await invoke<any[]>('list_attachments',{scope:{groupIds:['group-1']}});expect(rows).toHaveLength(1);expect(rows).toHaveLength(1);expect(rows[0]).toMatchObject({id:'asset-1',filename:'fixture.pdf',meetingId:'remote-1',groupId:'group-1',meetingTitle:'Server meeting',sizeBytes:12});expect(nativeCalls).toHaveLength(0);});

test('notes changed by another client retain the local draft and reject overwrite',async()=>{setLibrarySession(session,true);await invoke('api_get_meeting_notes',{meetingId:'remote-1'});const original=fixture.content.notes;fixture.content.notes={markdown:'Other client notes'};try{await expect(invoke('api_save_meeting_notes',{meetingId:'remote-1',markdown:'My pending draft',json:null})).rejects.toThrow('Keep your draft');expect(requests.filter(r=>r[2]==='PUT')).toHaveLength(0);}finally{fixture.content.notes=original;}});

test('helper Cohere and vocabulary preferences retain native ownership',async()=>{setLibrarySession(session,true);for(const command of ['api_get_post_call_transcript_config','api_save_post_call_transcript_config','api_get_vocabulary','api_save_global_vocabulary'])expect(await invoke<any>(command,{meetingId:null,provider:'cohere',model:'nano'})).toBe('local-result');expect(nativeCalls).toHaveLength(4);expect(requests).toHaveLength(0);});
test('pending captures cannot run the server placeholder through a local LLM or embedding model',async()=>{setLibrarySession(session,true);localCapture('pending');for(const command of ['api_process_transcript','index_meeting_embeddings'])await expect(invoke(command,{meetingId:'pending'})).rejects.toThrow('verified server transfer');expect(nativeCalls).toHaveLength(0);expect(requests).toHaveLength(0);});
test('server indexing status never invokes the local embedding runtime',async()=>{setLibrarySession(session,true);expect(await invoke<boolean>('get_meeting_index_status',{meetingId:'remote-1'})).toBe(false);expect(await invoke<string[]>('get_indexing_meetings')).toEqual([]);expect(nativeCalls).toHaveLength(0);});

test('index requests snapshot the server embedding job and meeting revision',async()=>{setLibrarySession(session,true);await invoke('index_meeting_embeddings',{meetingId:'remote-1'});expect(requests.at(-1)).toEqual(['alice','api/v1/meetings/remote-1/jobs','POST',{kind:'embed',revision:4}]);expect(nativeCalls).toHaveLength(0);});
test('audio keeps a raw native path for playback and waveform consumers',async()=>{setLibrarySession(session,true);fixture.assets=[{id:'audio-fixture',kind:'audio',complete:true}];try{expect(await invoke('api_get_meeting_audio',{meetingId:'remote-1'})).toMatchObject({path:'C:/cache/audio-fixture.webm',durationSeconds:8});expect(nativeCalls).toHaveLength(0);}finally{fixture.assets=[];}});

test('live image reads and writes keep native capture ownership while connected',async()=>{setLibrarySession(session,true);for(const command of ['list_meeting_images','save_meeting_image','delete_meeting_image'])expect(await invoke<string>(command,{live:true})).toBe('local-result');expect(nativeCalls).toHaveLength(3);expect(requests).toHaveLength(0);});

test('All Meetings receives renderable brief and topic buckets',async()=>{setLibrarySession(session,true);const {normalizeSummary}=await import('../src/lib/summary-buckets');fixture.content.metadata.summary_preview={summary:{title:'Summary',blocks:[{content:'Short brief'}]},topics:{title:'Topics',blocks:[{content:'Roadmap'}]}};try{const rows=await invoke<any[]>('api_get_meetings');expect(normalizeSummary(rows[0].summary_data)).toMatchObject({summary:['Short brief'],topics:['Roadmap']});}finally{delete fixture.content.metadata.summary_preview;}});

test('contact filtering is sent to the server instead of reading every contact’s actions',async()=>{setLibrarySession(session,true);await invoke('api_list_action_items',{personId:'tracy'});expect(requests.some(r=>r[1]==='api/v1/actions?person=tracy')).toBe(true);expect(nativeCalls).toHaveLength(0);});

test('server index details show retained source excerpts and label legacy previews',async()=>{setLibrarySession(session,true);fixture.content.metadata.embedding={vector:[1,0],model:'embeddinggemma2',text:'Exact indexed source',indexed_at:1};try{let details:any=await invoke('get_meeting_index_details',{meetingId:'remote-1'});expect(details.samples[0]).toMatchObject({text:'Exact indexed source',source:'meeting'});delete fixture.content.metadata.embedding.text;details=await invoke('get_meeting_index_details',{meetingId:'remote-1'});expect(details.samples[0]).toMatchObject({text:'Untouched source text',stale:true});}finally{delete fixture.content.metadata.embedding;}});

test('server attachment jobs show filename/progress and cancellation uses server ownership',async()=>{setLibrarySession(session,true);remoteJobs=[{id:'att',kind:'attachment_index',filename:'fixture.csv',stage:'embedding',progress:42,state:'running'},{id:'summary',kind:'summary',state:'queued'}];const jobs:any=await invoke('get_background_activity');expect(jobs[0]).toMatchObject({id:'att',label:'fixture.csv',stage:'embedding',progress:42,canPause:false});await invoke('control_background_activity',{action:'cancel'});expect(requests.some(r=>r[1]==='api/v1/jobs/att/cancel'&&r[2]==='POST')).toBe(true);expect(requests.some(r=>r[1]==='api/v1/jobs/summary/cancel'&&r[2]==='POST')).toBe(true);expect(nativeCalls.every(c=>['get_background_activity','control_background_activity'].includes(c[0]))).toBe(true);});

test('server serialized notes retain loss detection and save canonical blocks',async()=>{
 setLibrarySession(session,true);const old=fixture.content.notes;const serialized=JSON.stringify([{id:'note',type:'paragraph',content:'Original'}]);fixture.content.notes={markdown:'Original',notes_json:serialized};
 try{const notes:any=await invoke('api_get_meeting_notes',{meetingId:'remote-1'});expect(notes.json).toBe(serialized);
 await expect(invoke('api_save_meeting_notes',{meetingId:'remote-1',markdown:'Original',json:[{type:'paragraph',content:'Original'},null]})).rejects.toThrow('malformed');expect(requests.filter(r=>r[2]==='PUT')).toHaveLength(0);
 await invoke('api_save_meeting_notes',{meetingId:'remote-1',markdown:'Original',json:serialized});expect(requests.at(-1)[3].content.notes.json[0].id).toBe('note');
 }finally{fixture.content.notes=old;}
});
test('meeting index reports passage coverage and grounded excerpts',async()=>{
 setLibrarySession(session,true);fixture.content.metadata.embedding={vector:[1,0],passages:[{source_type:'transcript',text:'Exact passage'}],complete:false,embedded_passages:1,total_passages:2};
 try{const details:any=await invoke('get_meeting_index_details',{meetingId:'remote-1'});expect(details.records[0]).toMatchObject({chunks:1,incompleteCoverage:true,totalPassages:2});expect(details.samples[0].text).toBe('Exact passage');}finally{delete fixture.content.metadata.embedding;}
});

test('api_global_search emits native GlobalSearchHit DTO with attachment filename, location, chunk and group',async()=>{
 setLibrarySession(session,true);
 const hits=await invoke<any[]>('api_global_search',{query:'forecast',mode:'hybrid',limit:40,sourceKinds:['attachment','transcript']});
 expect(hits[0]).toMatchObject({kind:'attachment',id:'asset-1:0',title:'Budget.csv',snippet:'Row 4: Quarterly forecast increased',groupId:'group-1',transcriptId:'asset-1'});
 expect(hits[0].meetingId).toBeUndefined();
 expect(hits[1]).toMatchObject({kind:'transcript',id:'t1',title:'Server meeting',snippet:'Untouched source text',meetingId:'remote-1',transcriptId:'t1',audioStartTime:1.25,speaker:'You',timestamp:'2026-12-16'});
});

test('group detail derives attendance from overview without downloading full transcripts',async()=>{
 setLibrarySession(session,true);fixture.overview={participants:[{speaker:'Alex',personId:'named',messageCount:2,speakingSeconds:5,excerpt:'Named speech'}]};
 try{const group:any=await invoke('api_get_group',{groupId:'group-1'});expect(group.frequent[0]).toMatchObject({personId:'named',displayName:'Alex',meetingCount:1});expect(group.meetings[0].present).toEqual(['Alex']);expect(requests.some(r=>r[1]==='api/v1/meetings?group=group-1')).toBe(true);}finally{delete fixture.overview;}
});
test('index settings use aggregate statistics instead of scanning all meeting pages',async()=>{
 setLibrarySession(session,true);expect(await invoke('get_embedding_index_stats')).toMatchObject({totalMeetings:1,indexedMeetings:0});expect(requests).toHaveLength(1);expect(requests[0][1]).toBe('api/v1/index-stats');
});

test('opening an old server summary cannot overwrite durable action-only results',async()=>{
 setLibrarySession(session,true);const {syncMeetingActionItems}=await import('../src/lib/action-item-sync');
 expect(await syncMeetingActionItems('remote-1',{markdown:'## Action items\n- Old task'})).toEqual({changed:false});expect(requests).toHaveLength(0);expect(nativeCalls).toHaveLength(0);
});

test('batch commands route to the server in browser and Windows, never the local database',async()=>{
 setLibrarySession(session,true);
 for(const value of [false,true]){native=value;await invoke('start_meeting_batch',{meetingIds:['remote-1'],options:{summary:true}});await invoke('get_meeting_batch_status');await invoke('clear_completed_batch_entries');await invoke('reindex_everything');}
 native=true;expect(nativeCalls).toHaveLength(0);expect(requests.filter(r=>r[1]==='api/v1/batch'&&r[2]==='POST')).toHaveLength(2);expect(requests.filter(r=>r[1]==='api/v1/reindex-all')).toHaveLength(2);expect(requests.filter(r=>r[1]==='api/v1/batch/clear'&&r[2]==='POST')).toHaveLength(2);expect(requests.some(r=>r[2]==='DELETE')).toBe(false);
});

test('clearing server activity also clears local device history when native',async()=>{setLibrarySession(session,true);await invoke('clear_background_activity');expect(requests.at(-1).slice(1,3)).toEqual(['api/v1/jobs/clear','POST']);expect(nativeCalls.at(-1)[0]).toBe('clear_background_activity');});
test('search defaults come from the signed-in account preferences',async()=>{setLibrarySession(session,true);const settings:any=await invoke('get_embedding_settings');expect(settings.defaultSearchMode).toBe('semantic');expect(settings.semanticSearchEnabled).toBe(true);});

test('connected Windows activity includes local imports with correctly routed controls',async()=>{setLibrarySession(session,true);localJobs=[{id:'download',label:'YouTube import',status:'running',stage:'Downloading'}];const jobs:any[]=await invoke('get_background_activity');expect(jobs.find(j=>j.id==='local:download').label).toContain('YouTube import');await invoke('control_background_activity',{id:'local:download',action:'pause'});expect(nativeCalls.at(-1)).toEqual(['control_background_activity',{id:'download',action:'pause'}]);expect(requests.some(r=>r[1].includes('local:'))).toBe(false);});

test('meeting index details distinguish an unindexed video from its indexed transcript',async()=>{setLibrarySession(session,true);fixture.assets=[{id:'video-fixture',name:'video.mp4',kind:'video',complete:true}];fixture.content.metadata.embedding={vector:[1,0],passages:[{text:'Transcript passage'}]};try{const details:any=await invoke('get_meeting_index_details',{meetingId:'remote-1'});expect(details.records).toHaveLength(1);expect(details.videoSources[0]).toMatchObject({id:'video-fixture',status:'not indexed',chunks:0});await invoke('index_video_asset',{meetingId:'remote-1',assetId:'video-fixture'});expect(requests.at(-1).slice(1,3)).toEqual(['api/v1/assets/video-fixture/index','POST']);}finally{fixture.assets=[];delete fixture.content.metadata.embedding;}});

test('visual search preserves image/video types, frame seek identity and authenticated previews',async()=>{
 setLibrarySession(session,true);const asset='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';visualHits=[{sourceType:'image',attachmentId:'photo',chunkId:'photo:0',filename:'photo.avif',meetingId:'remote-1',snippet:'Visual similarity only'},{sourceType:'video',attachmentId:asset,chunkId:`${asset}:frame:3`,filename:'clip.mp4',meetingId:'remote-1',audioStartTime:12.5,snippet:'Visual similarity only'}];
 const hits:any[]=await invoke('api_global_search',{query:'dog',mode:'hybrid'});expect(hits[0]).toMatchObject({kind:'image',id:'photo',title:'photo.avif'});expect(hits[1]).toMatchObject({kind:'video',id:`${asset}:frame:3`,audioStartTime:12.5});expect(await invoke<string>('get_video_frame_preview',{meetingId:'remote-1',frameId:hits[1].id})).toContain('data:image/png');expect(requests.at(-1)[1]).toBe(`api/v1/assets/${asset}/frames/3`);
});

test('old OCR receipts cannot masquerade as successful visual indexing or queue on an old server',async()=>{
 setLibrarySession(session,true);attachmentAssets=[{id:'photo',name:'dog.avif',kind:'attachment',size:12},{id:'clip',name:'video.mp4',kind:'video',size:12}];attachmentIndexes=attachmentAssets.map(a=>({id:a.id,indexedAt:123,jobState:'done',aiEnabled:true}));
 const rows:any[]=await invoke('list_attachments',{scope:{meetingId:'remote-1'}});expect(rows).toHaveLength(2);expect(rows.every(a=>a.status==='visual reindex needed')).toBe(true);
 visualVersion=0;await expect(invoke('attachment_batch',{ids:['photo','clip'],action:'index'})).rejects.toThrow('older OCR-only indexer');expect(requests.filter(r=>r[2]==='POST')).toHaveLength(0);
 visualVersion=1;await invoke('attachment_batch',{ids:['photo','clip'],action:'index'});expect(requests.filter(r=>r[2]==='POST')).toHaveLength(2);expect(nativeCalls).toHaveLength(0);
 attachmentIndexes[0]={...attachmentIndexes[0],visualVersion:1,visualEmbedded:1,chunkCount:1};attachmentIndexes[1].jobState='running';const updated:any[]=await invoke('list_attachments',{scope:{meetingId:'remote-1'}});expect(updated.map(a=>a.status)).toEqual(['indexed','running']);
});

test('server participant counts include unloaded pages and overlap components without native calls',async()=>{
 setLibrarySession(session,true);const old=fixture.content.transcripts;
 fixture.content.transcripts=Array.from({length:105},(_,i)=>({id:`roster-${i}`,speaker:i===104?'Alex + Sam':'Alex',transcript:'Fixture',audio_start_time:i}));
 try{const metadata:any=await invoke('api_get_meeting_metadata',{meetingId:fixture.id});
  expect(metadata.speaker_label_counts).toEqual([{label:'Alex',count:104},{label:'Alex + Sam',count:1}]);
  const page:any=await invoke('api_get_meeting_transcripts',{meetingId:fixture.id,offset:0,limit:100});
  expect(page.transcripts).toHaveLength(100);expect(nativeCalls).toHaveLength(0);
 }finally{fixture.content.transcripts=old;}
});


test('migration and local compression retain native ownership while a server library is selected',async()=>{
 setLibrarySession(session,true);
 for(const command of ['get_meetily_migration','start_meetily_migration','control_meetily_migration','get_audio_compression_settings','save_audio_compression_settings','queue_audio_compression','get_audio_compression_jobs','clear_audio_compression_jobs'])
  expect(await invoke<string>(command,{destination:'fixture-account'})).toBe('local-result');
 expect(requests).toHaveLength(0);expect(nativeCalls).toHaveLength(8);
});

test('remote image and video detail categories activate the shared attachment previews',async()=>{
 setLibrarySession(session,true);attachmentAssets=[{id:'photo',name:'dog.JPG',kind:'attachment',size:12,complete:true},{id:'clip',name:'video.mp4',kind:'video',size:20,complete:true}];
 const rows:any[]=await invoke('list_attachments',{scope:{meetingId:'remote-1'}});
 expect(rows.map(a=>a.kind)).toEqual(['image','video']);
 expect(await invoke('get_attachment_details',{id:'photo'})).toMatchObject({attachment:{kind:'image',filename:'dog.JPG'},path:'blob:fixture-photo'});
 expect(await invoke('get_attachment_details',{id:'clip'})).toMatchObject({attachment:{kind:'video',filename:'video.mp4'},path:'blob:fixture-clip'});
 expect(nativeCalls).toHaveLength(0);
});

test('in-meeting keyword searches preserve mode, scope and visual-preview identity',async()=>{
 setLibrarySession(session,true);visualHits=[{sourceType:'video',attachmentId:'clip',chunkId:'clip:frame:3',filename:'clip.mp4',meetingId:'remote-1',audioStartTime:15,snippet:'timeline'}];
 const result:any=await invoke('search_meeting_transcript',{meetingId:'remote-1',query:'timeline',mode:'keyword'});
 expect(requests.find(r=>r[1]==='api/v1/search')?.[3]).toMatchObject({query:'timeline',mode:'keyword',meetingId:'remote-1',includeUngrouped:true,sourceKinds:['transcript','attachment','image','video']});
 expect(result.hits[0]).toMatchObject({preview:true,time:15});
});
