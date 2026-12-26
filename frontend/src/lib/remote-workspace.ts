import {isVisualAttachment,requireVisualIndex} from './server-attachment-index';
import {invoke as nativeInvoke} from '@tauri-apps/api/core';
import {isNative} from './server-api';
import {sha256} from '@noble/hashes/sha2.js';
import {splitSpeakerLabel,replaceSpeakerComponent} from '@/utils/speakerUtils';
import {serverApi,connectionScope,type ServerMeeting} from './server-api';
import type {ServerConnection} from './server-connection';
const records=new Map<string,number>();
const noteBases=new Map<string,string>();
const notesHash=(value:unknown)=>Array.from(sha256(new TextEncoder().encode(String(value??''))),b=>b.toString(16).padStart(2,'0')).join('');
function remember<T>(map:Map<string,T>,key:string,value:T){map.delete(key);map.set(key,value);if(map.size>2048)map.delete(map.keys().next().value!);}

export const REMOTE_WORKSPACE_COMMANDS=new Set([
 'save_meeting_image','delete_meeting_image','add_attachments','open_attachment','attachment_preview','search_meeting_transcript','ask_group_attachments','ask_live_assistant','list_voice_profiles','delete_voice_profile','enroll_voice_profile','enroll_person_voice','queue_voice_profile_learning','get_waveform_peaks','rename_meeting_speaker','reassign_transcript_speaker','api_list_people','api_create_person','api_update_person','api_delete_person','api_update_person_notes','api_get_person_profile','api_merge_people',
 'api_ask_workspace','api_ask_meeting','ask_person','ask_group','api_ask_group','api_global_search','search_group_content','api_generate_meeting_title',
 'get_transcript_annotations','get_group_annotations','add_inline_annotation','remove_inline_bookmark',
 'api_list_templates','api_get_templates','api_save_custom_template','api_delete_custom_template','api_is_custom_template',
 'attachment_batch','set_attachment_selection','get_embedding_settings','api_get_meeting_translations','list_meeting_translations','api_translate_meeting_transcript',
]);
export async function remoteWorkspaceCommand(command:string,args:Record<string,any>,session:ServerConnection,allMeetings:()=>Promise<ServerMeeting[]>,edit:(update:(m:ServerMeeting)=>void,id?:string)=>Promise<ServerMeeting>){
 const request=<T,>(path:string,method='GET',body?:unknown)=>serverApi.request<T>(session,path,method,body);
 const path=(kind:string,id?:string)=>`api/v1/workspace/${kind}${id?'/'+encodeURIComponent(id):''}`;
 const key=(kind:string,id:string)=>`${connectionScope(session)}|${kind}|${id}`;
 const read=async(kind:string,id:string)=>{const doc=await request<any>(path(kind,id));remember(records,key(kind,id),doc.revision);return doc.data;};
 const write=async(kind:string,id:string,data:any)=>{let revision=records.get(key(kind,id));if(revision===undefined){const current=await request<any>(path(kind,id));revision=current.revision;}const saved=await request<any>(path(kind,id),'PUT',{revision,data});remember(records,key(kind,id),saved.revision);return saved.data;};
 const list=async(kind:string)=>{const docs=await request<any[]>(path(kind));return docs.map(d=>{remember(records,key(kind,d.id),d.revision);return {...d.data,id:d.id};});};
 const linked=(m:ServerMeeting,t:Record<string,any>,id:string)=>{if((t.personId??t.person_id)===id)return true;const links=(m.content.metadata as any)?.person_speakers;return Array.isArray(links)&&links.some((link:any)=>(link.personId??link.person_id)===id&&splitSpeakerLabel(String(t.speaker??'')).includes(link.speakerLabel??link.speaker_label));};
 const participantRows=(m:ServerMeeting)=>m.overview?.participants??m.content.transcripts.map(t=>({speaker:String(t.speaker??''),personId:t.personId??t.person_id,messageCount:1,speakingSeconds:Math.max(0,Number(t.audio_end_time??t.end??0)-Number(t.audio_start_time??t.start??0)),excerpt:String(t.transcript??t.text??'')}));
 const belongs=(m:ServerMeeting,t:Record<string,any>,person:any,people:any[])=>linked(m,t,person.id)||(!t.personId&&!t.person_id&&splitSpeakerLabel(String(t.speaker??'')).some(label=>label.trim().toLowerCase()===person.displayName.trim().toLowerCase()&&people.filter(p=>p.displayName.trim().toLowerCase()===label.trim().toLowerCase()).length===1));
 const profile=async(id:string)=>{const person=await read('contacts',id);if(!person)throw new Error('Contact not found for this account.');remember(noteBases,key('contacts',id),notesHash(person.notes));const people=await list('contacts');const all=await allMeetings();const meetings=all.map(m=>{const rows=participantRows(m).filter(t=>belongs(m,t,{...person,id},people));const known=((m.content.metadata as any)?.person_speakers??[]).some((l:any)=>(l.personId??l.person_id)===id);return {meetingId:m.id,title:m.title,createdAt:m.created_at,messageCount:rows.reduce((n,t)=>n+t.messageCount,0),speakingSeconds:rows.reduce((n,t)=>n+t.speakingSeconds,0),excerpt:rows[0]?.excerpt??'',linked:known||rows.length>0};}).filter(m=>m.linked);const gs=await request<any[]>('api/v1/groups');const groupIds=new Set(all.filter(m=>meetings.some(row=>row.meetingId===m.id)).map(m=>m.group_id));return {...person,id,meetings,meetingCount:meetings.length,messageCount:meetings.reduce((n,m)=>n+m.messageCount,0),totalSpeakingSeconds:meetings.reduce((n,m)=>n+m.speakingSeconds,0),groups:gs.filter(g=>groupIds.has(g.id)),actionItems:await request(`api/v1/actions?person=${encodeURIComponent(id)}`)};};
 const ask=(body:any)=>request<any>('api/v1/ask','POST',body);
 const search=(body:any)=>request<any[]>('api/v1/search','POST',{includeUngrouped:true,...body});
 const voiceLearning=async(wait=true)=>{
  let targetMeetingId=args.meetingId;
  if(!targetMeetingId){
    const people=await list('contacts');const person=people.find(p=>p.id===args.personId);const meetings=await allMeetings();
    const summary=meetings.find(m=>participantRows(m).some(t=>args.speaker?splitSpeakerLabel(t.speaker).includes(args.speaker):person&&belongs(m,t,person,people))||!!person&&((m.content.metadata as any)?.person_speakers??[]).some((l:any)=>(l.personId??l.person_id)===person.id));targetMeetingId=summary?.id;
  }
  if(!targetMeetingId)throw new Error('Select a saved server meeting with this contact’s explicitly named speech.');
  const admitted=await request<{meetingId:string;revision:number;personId:string;speaker:string}>('api/v1/voice-profiles/admit','POST',{meetingId:targetMeetingId,personId:args.personId??null,speaker:args.speaker??null});
  if(isNative()){const learned=await nativeInvoke<any>('enroll_meetily_server_voice',{scope:connectionScope(session),meetingId:admitted.meetingId,personId:admitted.personId,speaker:admitted.speaker});return {...learned,meetings:learned.source_shares?.length??1};}
  const job=await request<any>(`api/v1/meetings/${encodeURIComponent(admitted.meetingId)}/jobs`,'POST',{kind:'voice_enroll',revision:admitted.revision,personId:admitted.personId,speaker:admitted.speaker});
  if(!wait)return;
  for(let i=0;i<360;i++){await new Promise(r=>setTimeout(r,2000));const current=await request<any>(`api/v1/jobs/${job.id}`);if(current?.state==='done'){const profiles=await request<any[]>('api/v1/voice-profiles');const profile=profiles.find(p=>p.person_id===admitted.personId);if(!profile)throw new Error('Voice was not saved. Review server processing status.');return {...profile,meetings:profile.meetings??profile.source_shares?.length??1};}if(current&&['failed','canceled'].includes(current.state))throw new Error(current.error??'Voice learning canceled');}
  throw new Error('Voice learning continues on the server. Reopen Voice Profiles to check it.');
 };
 switch(command){
 case 'save_meeting_image':{if(args.live)throw new Error('Live browser images belong to the recording draft.');const bytes=new Uint8Array(args.bytes??[]);if(!bytes.length||bytes.length>8*1024*1024)throw new Error('Image must be between 1 byte and 8 MB.');const png=bytes[0]===137&&bytes[1]===80&&bytes[2]===78&&bytes[3]===71,jpeg=bytes[0]===255&&bytes[1]===216&&bytes[2]===255;if(!png&&!jpeg)throw new Error('Only PNG and JPEG images are supported.');if(!Number.isFinite(args.audioTime)||args.audioTime<0)throw new Error('Invalid image timestamp');const file=new File([bytes],`image-${crypto.randomUUID()}.${png?'png':'jpg'}`,{type:png?'image/png':'image/jpeg'});await serverApi.attach(session,'meetings',args.meetingId,file,()=>{},{kind:'image',audioTime:args.audioTime});const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);const asset=[...m.assets].reverse().find(a=>a.name===file.name);if(!asset)throw new Error('Uploaded image is not visible yet. Refresh images.');return {id:asset.id,path:await serverApi.asset(session,asset),audioTime:asset.audio_time??0,createdAt:new Date().toISOString()};}
 case 'delete_meeting_image':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);if(!m.assets.some(a=>a.id===args.imageId&&a.kind==='image'))throw new Error('Image is not owned by this meeting.');return request(`api/v1/assets/${args.imageId}/index`,'DELETE');}

 case 'ask_live_assistant':return request('api/v1/ask-live','POST',{question:args.question,transcriptContext:args.transcriptContext,persona:args.persona??''});
 case 'ask_group_attachments':return (await ask({question:args.question,groupIds:[args.groupId],includeUngrouped:false})).answer;
 case 'search_meeting_transcript':{const models=await request<any>('api/v1/model-settings');const mode=(models.deviceEmbed||models.embed)?(args.mode??'hybrid'):'keyword';const hits=await search({meetingId:args.meetingId,query:args.query,mode,sourceKinds:['transcript','attachment','image','video']});return {mode,hits:hits.map(s=>({id:s.sourceType==='image'?s.attachmentId:(s.chunkId??s.transcriptId??s.attachmentId),text:s.snippet,time:s.audioStartTime,score:0,kind:s.sourceType,attachmentId:s.attachmentId,preview:!!s.attachmentId}))};}
 case 'add_attachments':if(!isNative())throw new Error('Use the browser attachment upload picker.');return nativeInvoke('upload_meetily_attachments',{scope:connectionScope(session),owner:args.meetingId?'meetings':'groups',id:args.meetingId??args.groupId,paths:args.paths??null});
 case 'open_attachment':if(isNative())return nativeInvoke('open_meetily_server_asset',{scope:connectionScope(session),id:args.id});window.open(`/api/v1/assets/${encodeURIComponent(args.id)}/content`,'_blank','noopener');return;
 case 'attachment_preview':{const frame=/^([0-9a-f-]{36}):frame:(\d+)$/i.exec(String(args.chunkId));if(frame)return (await request<any>(`api/v1/assets/${frame[1]}/frames/${frame[2]}`)).dataUrl;const id=String(args.chunkId).split(':')[0];const asset=await request<any>(`api/v1/assets/${encodeURIComponent(id)}`);if(!/\.(png|jpe?g|webp|gif|avif)$/i.test(asset.name))return '';return serverApi.asset(session,asset);}

 case 'list_voice_profiles':return (await request<any[]>('api/v1/voice-profiles')).map(p=>({...p,meetings:p.meetings??p.source_shares?.length??1}));
 case 'delete_voice_profile':return request(path('voice_profiles',args.personId),'DELETE');
 case 'enroll_voice_profile':case 'enroll_person_voice':return voiceLearning();
 case 'queue_voice_profile_learning':if(!args.personId)throw new Error('Choose a contact and a meeting for server voice learning.');return voiceLearning(false);
 case 'get_waveform_peaks':{const match=/^\/api\/v1\/assets\/([a-f0-9-]+)\/content$/.exec(args.filePath??'');if(!match)throw new Error('Invalid server audio URL.');return request(`api/v1/assets/${match[1]}/waveform`);}
 case 'api_list_people':{const people=await list('contacts');const meetings=await allMeetings();return people.map(p=>{const related=meetings.filter(m=>participantRows(m).some(t=>belongs(m,t,p,people))||((m.content.metadata as any)?.person_speakers??[]).some((l:any)=>(l.personId??l.person_id)===p.id));return {...p,meetingCount:related.length,lastSeenAt:related[0]?.created_at,groups:p.groups??[]};});}
 case 'rename_meeting_speaker':case 'reassign_transcript_speaker':{
  if(typeof args.from!=='string'||typeof args.to!=='string')throw new Error('A source and destination speaker label are required.');
  const to=String(args.to??'').trim();if(to.length>200)throw new Error('Speaker name is too long.');
  let person:any=null;
  if(to&&to!=='You'&&!/^(Speaker|Guest)\s*\d*$/i.test(to)){
   person=(await list('contacts')).find(p=>p.displayName.toLowerCase()===to.toLowerCase());
   if(!person){const id=crypto.randomUUID();person={...await write('contacts',id,{displayName:to,notes:'',meetingCount:0,groups:[]}),id};}
  }
  let count=0;const speaker=to||'Guest';
  await edit(m=>{m.content.transcripts=m.content.transcripts.map(t=>{
   if(command==='reassign_transcript_speaker'?String(t.id)!==args.transcriptId:!splitSpeakerLabel(String(t.speaker??'')).includes(args.from))return t;
   if(!splitSpeakerLabel(String(t.speaker??'')).includes(args.from))throw new Error('Speaker label changed. Refresh before renaming.');
   // Renaming changes display/contact links only, preserving source, text and times.
   const renamed=replaceSpeakerComponent(String(t.speaker??''),args.from,speaker);
   count++;return {...t,speaker:renamed,speaker_assignment:'manual',...(splitSpeakerLabel(renamed).length===1?{person_id:person?.id??null,personId:person?.id??null}:{})};
  });
   const meta=(m.content.metadata??{})as any;let links=Array.isArray(meta.person_speakers)?meta.person_speakers:[];
   if(!m.content.transcripts.some(t=>splitSpeakerLabel(String(t.speaker??'')).includes(args.from)))links=links.filter((link:any)=>(link.speakerLabel??link.speaker_label)!==args.from);
   if(person&&count)links=[...links.filter((link:any)=>!(link.personId===person.id&&link.speakerLabel===speaker)),{personId:person.id,speakerLabel:speaker,source:'manual'}];
   m.content.metadata={...meta,person_speakers:links};
  });return {speaker,count,removedName:!to};
 }
 case 'api_create_person':{const id=crypto.randomUUID();return {...await write('contacts',id,{...args,displayName:args.displayName.trim(),notes:'',meetingCount:0,groups:[]}),id};}
 case 'api_update_person':{const person=await read('contacts',args.personId);if(!person)throw new Error('Contact not found.');return {...await write('contacts',args.personId,{...person,...args}),id:args.personId};}
 case 'api_update_person_notes':{const person=await read('contacts',args.personId);if(!person)throw new Error('Contact not found.');const basis=noteBases.get(key('contacts',args.personId));if(basis!==undefined&&basis!==notesHash(person.notes))throw new Error('Contact notes changed on the server. Keep your draft and reload before saving.');await write('contacts',args.personId,{...person,notes:args.notes});remember(noteBases,key('contacts',args.personId),notesHash(args.notes));return;}
 case 'api_delete_person':await request(path('contacts',args.personId),'DELETE');return;
 case 'api_get_person_profile':return profile(args.personId);
 case 'api_merge_people':{const result=await request<any>('api/v1/contacts/merge','POST',args);records.delete(key('contacts',args.targetId));records.delete(key('contacts',args.sourceId));return result;}
 case 'api_ask_workspace':return ask(args);
 case 'api_ask_meeting':return (await ask({...args})).answer;
 case 'ask_person':return (await ask({...args})).answer;
 case 'api_ask_group':case 'ask_group':return (await ask({...args,groupIds:[args.groupId],includeUngrouped:false})).answer;
 case 'api_global_search':{const hits=await search({query:args.query,mode:args.mode??'keyword',groupIds:args.groupIds,includeUngrouped:args.includeUngrouped??true,sourceKinds:args.sourceKinds,limit:args.limit});return hits.map((s,i)=>{const isAttachment=!!s.attachmentId;const title=isAttachment?(s.filename||s.meetingTitle||'Attachment'):(s.meetingTitle||'');const snippet=isAttachment&&s.location&&!String(s.snippet??'').startsWith(`${s.location}:`)?`${s.location}: ${s.snippet??''}`:(s.snippet??'');return {kind:s.sourceType,id:s.sourceType==='image'?s.attachmentId:isAttachment?(s.chunkId??`${s.attachmentId??s.meetingId}-${i}`):(s.transcriptId??`${s.meetingId}-${i}`),title,snippet,meetingId:s.meetingId||undefined,groupId:s.groupId??undefined,audioStartTime:s.audioStartTime??undefined,transcriptId:isAttachment?(s.attachmentId??undefined):(s.transcriptId??undefined),speaker:s.speaker??undefined,timestamp:s.timestamp??undefined};});}
 case 'search_group_content':return (await search({query:args.query,mode:args.mode??'keyword',groupIds:[args.groupId]})).map(s=>{const isAttachment=!!s.attachmentId;const href=isAttachment?(s.meetingId?`/meeting-details?id=${encodeURIComponent(s.meetingId)}&section=attachments&attachment=${encodeURIComponent(s.attachmentId??'')}&chunk=${encodeURIComponent(s.chunkId??'')}`:`/groups?id=${encodeURIComponent(s.groupId??args.groupId)}&section=attachments&attachment=${encodeURIComponent(s.attachmentId??'')}&chunk=${encodeURIComponent(s.chunkId??'')}`):`/meeting-details?id=${encodeURIComponent(s.meetingId)}`;return {title:isAttachment?(s.filename||s.meetingTitle||'Attachment'):s.meetingTitle,text:isAttachment&&s.location?`${s.location}: ${s.snippet}`:s.snippet,kind:s.sourceType,href};});
 case 'api_generate_meeting_title':return request(`api/v1/meetings/${encodeURIComponent(args.meetingId)}/title`,'POST');
 case 'get_transcript_annotations':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);return (m.content.metadata as any)?.annotations??[];}
 case 'get_group_annotations':return request(`api/v1/groups/${args.groupId}/annotations`);
 case 'add_inline_annotation':{const a=args.annotation;if(!['bookmark','highlight'].includes(a?.kind))throw new Error('Invalid annotation.');await edit(m=>{if(!m.content.transcripts.some(t=>String(t.id)===a.transcriptId))throw new Error('Transcript changed. Refresh before bookmarking.');const meta=(m.content.metadata??{})as any;const rows=meta.annotations??[];m.content.metadata={...meta,annotations:[...rows.filter((r:any)=>r.id!==a.id),{...a,id:a.id||crypto.randomUUID()}]};});return;}
 case 'remove_inline_bookmark':await edit(m=>{const meta=(m.content.metadata??{})as any;m.content.metadata={...meta,annotations:(meta.annotations??[]).filter((a:any)=>!(a.kind==='bookmark'&&a.transcriptId===args.transcriptId))};});return;
 case 'api_get_templates':case 'api_list_templates':return [{id:'standard_meeting',name:'Standard meeting',description:'Topics, decisions and action items'},...await list('templates')];
 case 'api_save_custom_template':{const data=JSON.parse(args.templateJson);const id=args.templateId||crypto.randomUUID();if(id==='standard_meeting')throw new Error('Use a new ID for a custom template.');await write('templates',id,data);return id;}
 case 'api_delete_custom_template':if(args.templateId==='standard_meeting')throw new Error('Built-in template cannot be deleted.');await request(path('templates',args.templateId),'DELETE');return;
 case 'api_is_custom_template':return !!await read('templates',args.templateId);
 case 'attachment_batch':{const ids=Array.from(new Set<string>(args.ids??[]));if(ids.length>100)throw new Error('Select at most 100 attachments.');if(!['index','delete'].includes(args.action))throw new Error('Invalid attachment action.');if(args.action==='index'){const assets=await Promise.all(ids.map(id=>request<any>(`api/v1/assets/${encodeURIComponent(id)}`)));const visual=assets.find(isVisualAttachment);if(visual)await requireVisualIndex(request,visual.id);}for(const id of ids){await request(`api/v1/assets/${id}/index`,args.action==='delete'?'DELETE':'POST');}return;}
 case 'set_attachment_selection':for(const id of args.ids??[])await request(`api/v1/assets/${id}/selection`,'POST',{included:!!args.included});return;
 case 'get_embedding_settings':{const [models,doc]=await Promise.all([request<any>('api/v1/model-settings'),request<any>('api/v1/workspace/preferences/indexing')]);const preferences=doc.data??{};const active=models.deviceEmbed??models.embed;return {provider:models.deviceEmbed?'local':models.embed?'remote':'disabled',remoteModel:active?.model??'',semanticSearchEnabled:!!active&&preferences.semanticSearchEnabled!==false,defaultSearchMode:preferences.defaultSearchMode??(active?'hybrid':'keyword'),autoIndexAfterProcessing:true,dimensions:0,maxContext:2048};}
 case 'api_get_meeting_translations':case 'list_meeting_translations':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);const texts=new Map(m.content.transcripts.map(t=>[String(t.id),String(t.transcript??t.text??'')]));return Object.values((m.content.metadata as any)?.translations??{}).filter((t:any)=>Object.keys(t.sourceTexts??{}).length===texts.size&&Object.entries(t.sourceTexts??{}).every(([id,text])=>texts.get(id)===text));}
 case 'api_translate_meeting_transcript':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);const job=await request<any>(`api/v1/meetings/${m.id}/jobs`,'POST',{kind:'translation',revision:m.revision,targetLanguage:args.targetLanguage});for(let i=0;i<900;i++){await new Promise(r=>setTimeout(r,2000));const current=await request<any>(`api/v1/jobs/${job.id}`);if(current?.state==='done'){const ready=await request<ServerMeeting>(`api/v1/meetings/${m.id}`);return (ready.content.metadata as any)?.translations?.[args.targetLanguage];}if(current&&['failed','canceled'].includes(current.state))throw new Error(current.error??'Translation canceled');}throw new Error('Translation continues on the server. Reopen the meeting to check it.');}
 }
 throw new Error(`Unknown server workspace command: ${command}`);
}
