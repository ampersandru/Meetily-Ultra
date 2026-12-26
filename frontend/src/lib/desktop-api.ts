import {serverAttachmentKind,attachmentIndexStatus,requireVisualIndex} from './server-attachment-index';
import {remoteDocument,mutateRemoteTranscript} from './remote-transcript-editor';
import {isInternalMeetingAsset} from './server-assets';
import {REMOTE_WORKSPACE_COMMANDS,remoteWorkspaceCommand} from './remote-workspace';
/** Shared desktop view commands. Only the transport changes for a server library.
 * Server-owned commands never fall through to the local database on errors.
 */
import * as nativeCore from '@tauri-apps/api/core';
export * from '@tauri-apps/api/core';
import {parseSummaryData} from './summary-markdown';
import {normalizeBlockNoteBlocks} from './blocknote-normalize';
import {resolveActionOwner,syncServerActionItems,safeGeneratedOwner,type KnownContact} from './action-owner';
import {computeGroupPresence} from './group-presence';
import {librarySession,isRemoteLibrary,isLocalCapture} from './library-session';
import {sha256} from '@noble/hashes/sha2.js';
import {serverApi,connectionScope,isNative,notesText,transcriptText,type ServerMeeting,type ServerGroup,type ServerAsset,type MeetingPage} from './server-api';

export function convertFileSrc(path:string,protocol?:string){
 return /^(https?:|asset:|tauri:|blob:|data:|\/api\/v1\/)/.test(path)?path:nativeCore.convertFileSrc(path,protocol);
}
// The desktop notes command does not carry a revision. Keep an account-scoped,
// bounded fingerprint of the loaded field so another client's notes are not
// silently overwritten, while unrelated STT/summary revisions can still merge.
const noteBases=new Map<string,string>();
const noteFingerprint=(value:unknown)=>Array.from(sha256(new TextEncoder().encode(JSON.stringify(value??null))),b=>b.toString(16).padStart(2,'0')).join('');
function rememberNotes(key:string,value:unknown){noteBases.delete(key);noteBases.set(key,noteFingerprint(value));if(noteBases.size>256)noteBases.delete(noteBases.keys().next().value!);}
const object=(value:unknown):Record<string,any>=>value&&typeof value==='object'&&!Array.isArray(value)?value as Record<string,any>:{};
function wordTimings(value:unknown){
 if(Array.isArray(value))return value;
 if(typeof value==='string'){try{const parsed=JSON.parse(value);return Array.isArray(parsed)?parsed:undefined;}catch{return undefined;}}
 return undefined;
}
export async function serverCommand(command:string,args:Record<string,any>={}){
 const session=librarySession();if(!session)throw new Error('Sign in to the server library first.');
 const request=<T,>(path:string,method='GET',body?:unknown)=>serverApi.request<T>(session,path,method,body);
 const meeting=(id=args.meetingId)=>request<ServerMeeting>(`api/v1/meetings/${encodeURIComponent(id)}`);
 const edit=async(update:(m:ServerMeeting)=>void,id=args.meetingId)=>{const m=await meeting(id);update(m);return request<ServerMeeting>(`api/v1/meetings/${id}`,'PUT',{revision:m.revision,title:m.title,group_id:m.group_id,content:m.content});};
 const allMeetings=async(groupId?:string)=>{const rows:ServerMeeting[]=[];let after:string|null=null;do{const params=new URLSearchParams();if(after)params.set('after',after);if(groupId)params.set('group',groupId);const page:MeetingPage=await request<MeetingPage>(`api/v1/meetings${params.size?'?'+params:''}`);rows.push(...page.meetings);after=page.next;}while(after);return rows;};
 const groups=()=>request<ServerGroup[]>('api/v1/groups');
 const groupSummary=(g:ServerGroup,meetings:ServerMeeting[])=>({...object(g.metadata),id:g.id,name:g.name,meetingCount:meetings.filter(m=>m.group_id===g.id).length,createdAt:object(g.metadata).createdAt??'',lastMeetingAt:meetings.filter(m=>m.group_id===g.id).sort((a,b)=>b.created_at.localeCompare(a.created_at))[0]?.created_at});
 const transcripts=(m:ServerMeeting):Array<Record<string,any>>=>m.content.transcripts.map((t,i)=>({...t,id:String(t.id??`${m.id}-${i}`),text:transcriptText(t),timestamp:String(t.timestamp??''),words:wordTimings(t.words),audio_start_time:t.audio_start_time??t.start,audio_end_time:t.audio_end_time??t.end}));
 const summary=(m:ServerMeeting)=>{const raw=m.content.summary;const value=parseSummaryData(raw)??{};return {status:Object.keys(value).length?'completed':'idle',data:value,userEdited:object(m.content.metadata).summary_user_edited??false};};
 const knownContacts=async():Promise<KnownContact[]>=>((await request<Array<{id:string;data?:{displayName?:string}}>>('api/v1/workspace/contacts')).filter(c=>c?.id&&typeof c?.data?.displayName==='string').map(c=>({id:c.id,displayName:c.data!.displayName!})));
 const actionRows=(m:ServerMeeting,contacts?:KnownContact[])=>{
  const stored=object(m.content.metadata).action_items;
  return (Array.isArray(stored)?stored:[]).filter(a=>a&&typeof a==='object').map((raw:any)=>safeGeneratedOwner(raw,object(m.content.metadata).person_speakers??[],contacts)).map((a:any,index:number)=>({...a,id:String(a.id),meetingId:m.id,meetingTitle:m.title,meetingCreatedAt:m.created_at,groupId:m.group_id,text:a.text??'',ownerLabel:a.ownerLabel??a.owner_label??null,dueText:a.dueText??a.due_text??null,audioTime:a.audioTime??a.audio_time??null,transcriptId:a.transcriptId??a.transcript_id??null,done:!!a.done,source:a.source??'user',edited:!!a.edited,position:a.position??index,createdAt:a.createdAt??a.created_at??m.created_at,updatedAt:a.updatedAt??a.updated_at??m.created_at}));
 };
 const queue=async(kind:string)=>{const m=await meeting();return request<any>(`api/v1/meetings/${m.id}/jobs`,'POST',{kind,revision:m.revision,...(kind==='summary'?{customPrompt:args.customPrompt??'',templateId:args.templateId??null,summaryLanguage:args.summaryLanguage??null}:kind==='action_items'?{summaryLanguage:args.summaryLanguage??null}:{})});};
 if(REMOTE_WORKSPACE_COMMANDS.has(command))return remoteWorkspaceCommand(command,args,session,allMeetings,edit);
 switch(command){
 case 'api_get_meetings':return (await allMeetings()).map(m=>({...m,summary_data:JSON.stringify(object(m.content.metadata).summary_preview??parseSummaryData(m.content.summary)??{}),named_participants:[...new Set((m.overview?.participants??transcripts(m)).map(t=>t.speaker).filter(s=>s&&!/^(Guest|Speaker)\s*\d*$/i.test(s)))]}));
 case 'api_get_meeting':case 'api_get_meeting_metadata':{
  const m=await meeting();const rows=transcripts(m);const counts=new Map<string,number>();
  // This API response contains the entire server transcript, independent of the
  // UI's loaded page. Keep overlap labels intact for the shared roster reducer.
  for(const row of rows){const label=row.speaker?.trim();if(label)counts.set(label,(counts.get(label)??0)+1);}
  return {...m,updated_at:m.created_at,speakers:[...counts.keys()],speaker_label_counts:Array.from(counts,([label,count])=>({label,count})),transcripts:rows};
 }
 case 'api_get_meeting_transcripts':{const rows=transcripts(await meeting());const offset=args.offset??0;return {transcripts:rows.slice(offset,offset+(args.limit??100)),total_count:rows.length,has_more:offset+(args.limit??100)<rows.length};}
 case 'api_get_summary':{const m=await meeting();const result=summary(m);const jobs=await request<any[]>('api/v1/jobs');const job=jobs.filter(j=>j.meeting_id===m.id&&j.kind==='summary').sort((a,b)=>b.created_at-a.created_at)[0];return {...result,status:job&&['queued','running'].includes(job.state)?'processing':job?.state==='failed'?'failed':result.status,error:job?.error,process_id:job?.id};}
 case 'api_get_meeting_summary_language':case 'api_get_meeting_detected_summary_language':{const m=await meeting();return {language:object(m.content.metadata)[command.includes('detected')?'detected_summary_language':'summary_language']??null,storage:'metadata'};}
 case 'api_save_meeting_summary_language':case 'api_save_meeting_detected_summary_language':{await edit(m=>{m.content.metadata={...object(m.content.metadata),[command.includes('detected')?'detected_summary_language':'summary_language']:args.summaryLanguage??args.language??null};});return {language:args.summaryLanguage??args.language??null,storage:'metadata'};}
 case 'api_get_meeting_notes':{const m=await meeting();rememberNotes(`${connectionScope(session)}|${m.id}`,m.content.notes);const n=object(m.content.notes);const rawJson=n.json??n.notes_json??null;return {markdown:notesText(m.content.notes),json:rawJson,updatedAt:m.created_at};}
 case 'api_save_meeting_notes':{const key=`${connectionScope(session)}|${args.meetingId}`;const normalized=args.json==null?null:normalizeBlockNoteBlocks(args.json);if(args.json!=null&&(!normalized?.blocks||normalized.hadInvalid))throw new Error('Refusing to save malformed note blocks.');const cleanJson=normalized?.blocks??null;const saved=await edit(m=>{const basis=noteBases.get(key);if(basis&&basis!==noteFingerprint(m.content.notes))throw new Error('Notes changed on the server. Keep your draft and reload before saving.');m.content.notes={markdown:args.markdown,json:cleanJson};});rememberNotes(key,saved.content.notes);return;}
 case 'api_save_meeting_title':return edit(m=>{m.title=args.title;m.content.metadata={...object(m.content.metadata),title_manual:true};});
 case 'api_save_meeting_summary':case 'api_save_summary':case 'api_update_summary':case 'api_update_summary_content':return edit(m=>{m.content.summary=args.summary??args.data??{markdown:args.markdown,summary_json:args.summaryJson};m.content.metadata={...object(m.content.metadata),summary_user_edited:args.userEdit!==false};});
 case 'api_delete_meeting':await request(`api/v1/meetings/${args.meetingId}`,'DELETE');return {status:'success'};
 case 'api_list_groups':{const [g,m]=await Promise.all([groups(),allMeetings()]);return g.map(g=>groupSummary(g,m));}
 case 'api_get_group':{const [g,all,contacts]=await Promise.all([request<ServerGroup>(`api/v1/groups/${args.groupId}`),allMeetings(args.groupId),knownContacts()]);const groupMeetings=all.filter(m=>m.group_id===g.id);const presence=computeGroupPresence(groupMeetings,contacts,args.query);return {...groupSummary(g,all),...presence};}
 case 'api_create_group':{const g=await request<ServerGroup>('api/v1/groups','POST',{name:args.name,metadata:{...args,createdAt:new Date().toISOString()}});return groupSummary(g,[]);}
 case 'api_update_group':{const current=await request<ServerGroup>(`api/v1/groups/${args.groupId}`);const g=await request<ServerGroup>(`api/v1/groups/${args.groupId}`,'PUT',{name:args.name,metadata:{...object(current.metadata),...args}});return groupSummary(g,await allMeetings());}
 case 'api_delete_group':return request(`api/v1/groups/${args.groupId}`,'DELETE');
 case 'api_get_meeting_group':{const m=await meeting();const g=(await groups()).find(g=>g.id===m.group_id);return g?groupSummary(g,[]):null;}
 case 'api_set_meeting_group':await edit(m=>{m.group_id=args.groupId;});return;
 case 'api_set_meetings_group':for(const id of args.meetingIds)await edit(m=>{m.group_id=args.groupId;},id);return args.meetingIds.length;
 case 'api_get_meeting_audio':{
  const m=await meeting();
  const primary=['audio','microphone','system'].map(kind=>m.assets.find(a=>a.complete&&a.kind===kind)).find(Boolean);
  const video=m.assets.find(a=>a.complete&&a.kind==='video');
  const path=primary?await serverApi.assetPath(session,primary,!!args.compatiblePlayback):null;
  return {durationSeconds:m.duration_seconds,path,micPath:primary?.kind==='microphone'?path:null,systemPath:primary?.kind==='system'?path:null,videoPath:video?await serverApi.assetPath(session,video):null};
 }
 case 'get_search_image_preview':{const asset=await request<ServerAsset>(`api/v1/assets/${encodeURIComponent(args.imageId)}`);return serverApi.asset(session,asset);}
 case 'get_video_frame_preview':{const match=/^([0-9a-f-]{36}):frame:(\d+)$/i.exec(args.frameId??'');if(!match)throw new Error('Frame is not a server video result.');return (await request<any>(`api/v1/assets/${match[1]}/frames/${match[2]}`)).dataUrl;}
 case 'index_video_asset':await requireVisualIndex(request,args.assetId);return request(`api/v1/assets/${encodeURIComponent(args.assetId)}/index`,'POST');
 case 'index_meeting_embeddings':return queue('embed');
 case 'get_indexing_meetings':return (await request<any[]>('api/v1/jobs')).filter(j=>j.kind==='embed'&&['queued','running'].includes(j.state)).map(j=>j.meeting_id);
 case 'get_meeting_index_status':return Array.isArray(object(object((await meeting()).content.metadata).embedding).vector);
 case 'get_meeting_index_details':{const [m,models]=await Promise.all([meeting(),request<any>('api/v1/model-settings')]);const embedding=object(object(m.content.metadata).embedding);const vector=embedding.vector;const passages=Array.isArray(embedding.passages)?embedding.passages:[];const text=transcripts(m).map(t=>t.text).join(' ');const videos=m.assets.filter(a=>a.complete&&(a.kind==='video'||/\.(mp4|webm|mkv|mov|avi)$/i.test(a.name))).slice(0,20);const jobs=videos.length?await request<any[]>('api/v1/jobs'):[];const videoSources=await Promise.all(videos.map(async a=>{const index=await request<any>(`api/v1/assets/${a.id}/index`);const latest=jobs.find(j=>j.asset_id===a.id);const job=latest&&['queued','running','failed','cancel_requested'].includes(latest.state)?latest:undefined;return {visualEmbedded:index.visualEmbedded,visualTotal:index.visualTotal,visualVersion:index.visualVersion,coverage:index.videoCoverage,id:a.id,name:a.name,status:job?.state??(index.status==='indexed'?(Number(index.visualVersion)>=1?'indexed':'OCR only — visual reindex needed'):'not indexed'),error:job?.error??null,chunks:Array.isArray(index.chunks)?index.chunks.length:0,incompleteCoverage:index.incompleteCoverage===true};}));return {videoSources,provider:models.deviceEmbed?'local':'server',activeModel:models.deviceEmbed?.model??models.embed?.model??null,transcriptSegments:m.content.transcripts.length,transcriptCharacters:text.length,records:Array.isArray(vector)?[{source:'meeting',model:embedding.model??embedding.model_identity,chunks:passages.length||1,dimensions:vector.length,characters:text.length,bytes:(passages.length||1)*vector.length*8,indexedAt:embedding.indexed_at??null,requiresReindex:models.deviceEmbed?!String(embedding.model_identity).startsWith('desktop:embeddinggemma:v1:'):!!models.embed?.model_identity&&embedding.model_identity!==models.embed.model_identity,incompleteCoverage:embedding.complete===false,embeddedPassages:embedding.embedded_passages,totalPassages:embedding.total_passages}]:[],samples:passages.length?passages.slice(0,20).map((p:any,index:number)=>({source:p.source_type??'transcript',index,text:p.text??'',stale:false})):Array.isArray(vector)?[{source:'meeting',index:0,text:(typeof embedding.text==='string'?embedding.text:text).slice(0,2400),stale:typeof embedding.text!=='string'}]:[]};}
 case 'start_meeting_batch':return request('api/v1/batch','POST',args);
 case 'get_meeting_batch_status':return request('api/v1/batch');
 case 'clear_completed_batch_entries':return request('api/v1/batch/clear','POST');
 case 'reindex_everything':return request('api/v1/reindex-all','POST');
 case 'get_embedding_index_stats':return request('api/v1/index-stats');
 case 'clear_background_activity':{await request('api/v1/jobs/clear','POST');if(isNative())await nativeCore.invoke('clear_background_activity');return;}
 case 'get_background_activity':{const remote=(await request<any[]>('api/v1/jobs')).map(j=>({id:j.id,meetingId:j.meeting_id,label:j.label??j.filename??j.kind,stage:j.error??j.stage??j.kind,status:j.state==='cancel_requested'?'cancelling':j.state,progress:j.progress??null,canPause:false,canCancel:true}));const local=isNative()?await nativeCore.invoke<any[]>('get_background_activity'):[];return [...remote,...(Array.isArray(local)?local:[]).map(j=>({...j,id:`local:${j.id}`,label:`This device: ${j.label}`}))];}
 case 'control_background_activity':{if(isNative()&&typeof args.id==='string'&&args.id.startsWith('local:'))return nativeCore.invoke('control_background_activity',{id:args.id.slice(6),action:args.action});if(args.action!=='cancel'){if(isNative())return nativeCore.invoke('control_background_activity',{id:null,action:args.action});throw new Error('Server jobs support cancellation between safe steps. Pause/resume is not available.');}if(isNative()&&!args.id)await nativeCore.invoke('control_background_activity',{id:null,action:'cancel'});const jobs=args.id?[{id:args.id,state:'running'}]:await request<any[]>('api/v1/jobs');for(const job of jobs.filter(j=>['queued','running'].includes(j.state)))await request(`api/v1/jobs/${job.id}/cancel`,'POST');return;}
 case 'api_list_action_items':{const query=new URLSearchParams();if(args.groupId)query.set('group',args.groupId);if(args.personId)query.set('person',args.personId);const rows=args.meetingId?actionRows(...await Promise.all([meeting(),knownContacts()])):await request<any[]>(`api/v1/actions?${query}`);return rows.filter(a=>(!args.personId||(a.personId??a.person_id)===args.personId)&&(!args.openOnly||!a.done)).slice(0,args.limit??1000);}
 case 'api_create_action_item':{const people=await knownContacts();let created:any;await edit(m=>{const rows=actionRows(m,people);const links=Array.isArray(object(m.content.metadata).person_speakers)?object(m.content.metadata).person_speakers:[];const resolved=resolveActionOwner(args.ownerLabel,args.personId,links,people);created={...args,id:crypto.randomUUID(),personId:resolved.personId,personName:resolved.personName,source:'user',edited:true,done:false,position:rows.length,createdAt:new Date().toISOString(),updatedAt:new Date().toISOString()};m.content.metadata={...object(m.content.metadata),action_items:[...rows,created]};});return created;}
 case 'api_sync_ai_action_items':{const people=await knownContacts();let rows:any[]=[];await edit(m=>{const meta=object(m.content.metadata);if(meta.action_fingerprint===args.sourceFingerprint&&meta.action_owner_version===2){rows=actionRows(m,people);return;}const links=Array.isArray(meta.person_speakers)?meta.person_speakers:[];rows=syncServerActionItems(actionRows(m,people),Array.isArray(args.items)?args.items:[],links,people,new Date().toISOString());m.content.metadata={...meta,action_items:rows,action_fingerprint:args.sourceFingerprint,action_owner_version:2};});return rows;}
 case 'api_update_action_item':case 'api_delete_action_item':{const item=(await request<any[]>(`api/v1/actions?id=${encodeURIComponent(args.id)}`))[0];if(!item)throw new Error('Action item unavailable.');const people=command==='api_delete_action_item'?[]:await knownContacts();let result:any;await edit(current=>{const items=actionRows(current,people);const links=Array.isArray(object(current.content.metadata).person_speakers)?object(current.content.metadata).person_speakers:[];result=items.find(a=>a.id===args.id);current.content.metadata={...object(current.content.metadata),action_items:command==='api_delete_action_item'?items.filter(a=>a.id!==args.id):items.map(a=>{if(a.id!==args.id)return a;const nextOwnerLabel=args.ownerLabel!==undefined?args.ownerLabel:a.ownerLabel;const resolved=args.personId!==undefined?resolveActionOwner(nextOwnerLabel,args.personId,links,people):nextOwnerLabel!==a.ownerLabel?resolveActionOwner(nextOwnerLabel,null,links,people):{personId:a.personId??a.person_id??null,personName:a.personName??null};const updated={...a,...args,ownerLabel:nextOwnerLabel,personId:resolved.personId,personName:resolved.personName,edited:true,updatedAt:new Date().toISOString()};result=updated;return updated;})};},item.meetingId);return result;}
 case 'list_meeting_images':{const m=await meeting();return Promise.all(m.assets.filter(a=>a.complete&&a.kind==='image').map(async a=>({id:a.id,path:await serverApi.asset(session,a),audioTime:a.audio_time??0,createdAt:m.created_at})));}
 case 'api_list_people':case 'api_list_unsynced_action_meetings':case 'get_transcript_annotations':case 'list_meeting_translations':case 'api_get_templates':case 'api_list_templates':return [];
 case 'api_get_transcript_config':return isNative()?nativeCore.invoke(command,args):{provider:'server',model:'server'};
 case 'api_save_transcript_config':if(isNative())return nativeCore.invoke(command,args);throw new Error('Local transcription settings require a desktop client.');
 case 'api_get_model_config':return {provider:'custom-openai',model:'server'};
 case 'api_get_custom_openai_config':return null;
 case 'api_get_api_key':return null;
 case 'get_ollama_models':return [];
 case 'get_meetily_post_call_target':return null;
 case 'api_generate_summary':case 'api_process_summary':case 'api_process_transcript':{const job=await queue('summary');return {...job,process_id:job.id};}
 case 'api_generate_action_items':{const job=await queue('action_items');return {...job,process_id:job.id};}
 case 'api_cancel_summary':{const jobs=await request<any[]>('api/v1/jobs');for(const job of jobs.filter(j=>j.meeting_id===args.meetingId&&j.kind==='summary'&&['queued','running'].includes(j.state)))await request(`api/v1/jobs/${job.id}/cancel`,'POST');return;}
 case 'get_group_annotations':return [];
 case 'get_attachment_details':{const asset=await request<ServerAsset>(`api/v1/assets/${args.id}`);const index=await request<any>(`api/v1/assets/${args.id}/index`);return {attachment:{id:asset.id,filename:asset.name,kind:serverAttachmentKind(asset.name,asset.kind),sizeBytes:asset.size,aiEnabled:index.aiEnabled,status:index.status},path:args.indexOnly?'':await serverApi.asset(session,asset),chunks:index.chunks,incompleteCoverage:index.incompleteCoverage,embeddedPassages:index.embeddedPassages,totalPassages:index.totalPassages};}

 case 'get_transcript_document':return remoteDocument(await meeting());
 case 'edit_transcript':return remoteDocument(await edit(m=>mutateRemoteTranscript(m,args.revision,args.expected,args.edit)));
 case 'list_attachments':{const scope=args.scope??{};const filters=scope.meetingId?[`meeting=${encodeURIComponent(scope.meetingId)}`]:scope.groupIds?.length?scope.groupIds.map((id:string)=>`group=${encodeURIComponent(id)}`):[''];const indexRows=await request<any[]>('api/v1/attachment-indexes');const indexes=new Map(indexRows.map(i=>[i.id,i]));const rows:any[]=[];for(const filter of filters)rows.push(...await request<any[]>(`api/v1/assets${filter?'?'+filter:''}`));return [...new Map(rows.map(a=>[a.id,a])).values()].filter(a=>['attachment','image','video'].includes(a.kind)&&!isInternalMeetingAsset(a)).map(a=>({id:a.id,meetingId:a.meeting_id,groupId:a.group_id,meetingTitle:a.meeting_title,filename:a.name,kind:serverAttachmentKind(a.name,a.kind),sizeBytes:a.size,aiEnabled:!!indexes.get(a.id)?.aiEnabled,error:indexes.get(a.id)?.error,indexedAt:indexes.get(a.id)?.indexedAt,status:attachmentIndexStatus(a,indexes.get(a.id))}));}

 default:
   // No remote meeting ID may be interpreted as a local database identifier.
   throw new Error(`This operation is not available for the server library yet: ${command}`);
 }
}
export async function invoke<T=unknown>(command:string,args?:Record<string,any>,options?:any):Promise<T>{
 if(isNative()&&['get_meetily_migration','start_meetily_migration','control_meetily_migration','get_audio_compression_settings','save_audio_compression_settings','queue_audio_compression','get_audio_compression_jobs','clear_audio_compression_jobs'].includes(command))return nativeCore.invoke<T>(command,args,options);
 if(isNative()&&args?.localCapture===true&&['list_attachments','get_attachment_details','attachment_batch','set_attachment_selection','add_attachments'].includes(command))return nativeCore.invoke<T>(command,args,options);
 if(isNative()&&args?.live===true&&['list_meeting_images','save_meeting_image','delete_meeting_image'].includes(command))return nativeCore.invoke<T>(command,args,options);
 if(isNative()&&command==='get_waveform_peaks')return nativeCore.invoke<T>(command,args,options);
 if(isNative()&&['api_get_transcript_config','api_save_transcript_config','api_get_post_call_transcript_config','api_save_post_call_transcript_config','api_get_vocabulary','api_save_global_vocabulary'].includes(command)&&!args?.meetingId)return nativeCore.invoke<T>(command,args,options);
 // A recording has a local identity until upload verification. Starting server
 // inference here used to invoke the local LLM with the server placeholder config.
 if(isRemoteLibrary()&&isLocalCapture(args?.meetingId)&&['api_process_transcript','api_generate_summary','api_process_summary','api_generate_action_items','index_meeting_embeddings'].includes(command))throw new Error('Wait for the verified server transfer before summarizing or indexing this meeting.');
 if(isRemoteLibrary()&&!isLocalCapture(args?.meetingId)&&(args?.meetingId||args?.groupId||REMOTE_WORKSPACE_COMMANDS.has(command)||(command.includes('attachment')&&!isLocalCapture(args?.scope?.meetingId))||command.startsWith('api_')||['start_meeting_batch','get_meeting_batch_status','clear_completed_batch_entries','reindex_everything','get_indexing_meetings','get_embedding_index_stats','get_background_activity','clear_background_activity','control_background_activity','list_attachments','get_transcript_annotations','list_meeting_translations','list_meeting_images','get_transcript_document','get_meetily_post_call_target'].includes(command)))return await serverCommand(command,args) as T;
 if(isNative()||!isRemoteLibrary())return nativeCore.invoke<T>(command,args,options);
 // Browser-only device/runtime preferences have no native owner. Mutations are
 // rejected, never represented as a successful local configuration write.
 const readDefaults:Record<string,unknown>={get_recording_state:{is_recording:false,is_paused:false},is_recording:false,get_labs_settings:{},get_user_name:'',get_recording_preferences:{},get_background_activity:[],list_import_jobs:[],get_batch_jobs:[],get_ollama_models:[],get_transcript_annotations:[],get_meetily_client_options:{enabled:true,configured:true,live:'off',post:'server',auto_upload:true},get_transcription_runtime_status:{},get_meetily_host_status:{running:false,address:null}};
 if(command in readDefaults)return readDefaults[command] as T;
 throw new Error(`Desktop-only operation: ${command}`);
}
