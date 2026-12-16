import {sha256} from '@noble/hashes/sha2.js';
import {splitSpeakerLabel,replaceSpeakerComponent} from '@/utils/speakerUtils';
import {serverApi,connectionScope,type ServerMeeting} from './server-api';
import type {ServerConnection} from './server-connection';
const records=new Map<string,number>();
const noteBases=new Map<string,string>();
const notesHash=(value:unknown)=>Array.from(sha256(new TextEncoder().encode(String(value??''))),b=>b.toString(16).padStart(2,'0')).join('');
function remember<T>(map:Map<string,T>,key:string,value:T){map.delete(key);map.set(key,value);if(map.size>2048)map.delete(map.keys().next().value!);}

export const REMOTE_WORKSPACE_COMMANDS=new Set([
 'list_voice_profiles','delete_voice_profile','enroll_voice_profile','enroll_person_voice','queue_voice_profile_learning','get_waveform_peaks','rename_meeting_speaker','reassign_transcript_speaker','api_list_people','api_create_person','api_update_person','api_delete_person','api_update_person_notes','api_get_person_profile','api_merge_people',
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
 const profile=async(id:string)=>{const person=await read('contacts',id);if(!person)throw new Error('Contact not found for this account.');remember(noteBases,key('contacts',id),notesHash(person.notes));const meetings=(await allMeetings()).map(m=>{const rows=m.content.transcripts.filter(t=>linked(m,t,id));return {meetingId:m.id,title:m.title,createdAt:m.created_at,messageCount:rows.length,speakingSeconds:rows.reduce((n,t)=>n+Math.max(0,Number(t.audio_end_time??t.end??0)-Number(t.audio_start_time??t.start??0)),0),excerpt:String(rows[0]?.transcript??rows[0]?.text??'')};}).filter(m=>m.messageCount);return {...person,id,meetings,meetingCount:meetings.length,messageCount:meetings.reduce((n,m)=>n+m.messageCount,0),totalSpeakingSeconds:meetings.reduce((n,m)=>n+m.speakingSeconds,0),groups:[],actionItems:[]};};
 const ask=(body:any)=>request<any>('api/v1/ask','POST',body);
 const search=(body:any)=>request<any[]>('api/v1/search','POST',body);
 const voiceLearning=async(wait=true)=>{
  const people=await list('contacts');const meetings=await allMeetings();
  let person=people.find(p=>p.id===args.personId);
  const selected=meetings.find(m=>(!args.meetingId||m.id===args.meetingId)&&m.content.transcripts.some(t=>args.speaker?t.speaker===args.speaker:person&&linked(m,t,person.id)));
  if(!selected)throw new Error('Select a saved server meeting with this contact’s explicitly named speech.');
  if(!person)person=people.find(p=>selected.content.transcripts.some(t=>t.speaker===args.speaker&&linked(selected,t,p.id)));
  if(!person)throw new Error('Link this speaker to a server contact before learning.');
  const row=selected.content.transcripts.find(t=>linked(selected,t,person.id)&&(!args.speaker||t.speaker===args.speaker));const speaker=args.speaker??row?.speaker;
  if(!speaker)throw new Error('Name the speaker before learning.');
  const job=await request<any>(`api/v1/meetings/${selected.id}/jobs`,'POST',{kind:'voice_enroll',revision:selected.revision,personId:person.id,speaker});
  if(!wait)return;
  for(let i=0;i<360;i++){await new Promise(r=>setTimeout(r,2000));const jobs=await request<any[]>('api/v1/jobs');const current=jobs.find(j=>j.id===job.id);if(current?.state==='done'){const profiles=await request<any[]>('api/v1/voice-profiles');const profile=profiles.find(p=>p.person_id===person.id);if(!profile)throw new Error('Voice was not saved. Review server processing status.');return {...profile,meetings:profile.source_shares?.length??1};}if(current&&['failed','canceled'].includes(current.state))throw new Error(current.error??'Voice learning canceled');}
  throw new Error('Voice learning continues on the server. Reopen Voice Profiles to check it.');
 };
 switch(command){
 case 'list_voice_profiles':return (await request<any[]>('api/v1/voice-profiles')).map(p=>({...p,meetings:p.source_shares?.length??1}));
 case 'delete_voice_profile':return request(path('voice_profiles',args.personId),'DELETE');
 case 'enroll_voice_profile':case 'enroll_person_voice':return voiceLearning();
 case 'queue_voice_profile_learning':if(!args.personId)throw new Error('Choose a contact and a meeting for server voice learning.');return voiceLearning(false);
 case 'get_waveform_peaks':{const match=/^\/api\/v1\/assets\/([a-f0-9-]+)\/content$/.exec(args.filePath??'');if(!match)throw new Error('Invalid server audio URL.');return request(`api/v1/assets/${match[1]}/waveform`);}
 case 'api_list_people':{const people=await list('contacts');const meetings=await allMeetings();return people.map(p=>{const related=meetings.filter(m=>m.content.transcripts.some(t=>linked(m,t,p.id)));return {...p,meetingCount:related.length,lastSeenAt:related[0]?.created_at,groups:p.groups??[]};});}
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
 case 'api_global_search':{const hits=await search({query:args.query,mode:args.mode??'keyword',groupIds:args.groupIds,includeUngrouped:args.includeUngrouped??true});return hits.map((s,i)=>({kind:s.sourceType,id:s.transcriptId??s.attachmentId??`${s.meetingId}-${i}`,meetingId:s.meetingId,title:s.meetingTitle,snippet:s.snippet,audioStartTime:s.audioStartTime,transcriptId:s.transcriptId}));}
 case 'search_group_content':return (await search({query:args.query,mode:args.mode??'keyword',groupIds:[args.groupId]})).map(s=>({title:s.meetingTitle,text:s.snippet,kind:s.sourceType,href:`/meeting-details?id=${encodeURIComponent(s.meetingId)}`}));
 case 'api_generate_meeting_title':return request(`api/v1/meetings/${encodeURIComponent(args.meetingId)}/title`,'POST');
 case 'get_transcript_annotations':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);return (m.content.metadata as any)?.annotations??[];}
 case 'get_group_annotations':return (await allMeetings()).filter(m=>m.group_id===args.groupId).flatMap(m=>((m.content.metadata as any)?.annotations??[]).map((a:any)=>({...a,meetingId:m.id,meetingTitle:m.title})));
 case 'add_inline_annotation':{const a=args.annotation;if(!['bookmark','highlight'].includes(a?.kind))throw new Error('Invalid annotation.');await edit(m=>{if(!m.content.transcripts.some(t=>String(t.id)===a.transcriptId))throw new Error('Transcript changed. Refresh before bookmarking.');const meta=(m.content.metadata??{})as any;const rows=meta.annotations??[];m.content.metadata={...meta,annotations:[...rows.filter((r:any)=>r.id!==a.id),{...a,id:a.id||crypto.randomUUID()}]};});return;}
 case 'remove_inline_bookmark':await edit(m=>{const meta=(m.content.metadata??{})as any;m.content.metadata={...meta,annotations:(meta.annotations??[]).filter((a:any)=>!(a.kind==='bookmark'&&a.transcriptId===args.transcriptId))};});return;
 case 'api_get_templates':case 'api_list_templates':return [{id:'standard_meeting',name:'Standard meeting',description:'Topics, decisions and action items'},...await list('templates')];
 case 'api_save_custom_template':{const data=JSON.parse(args.templateJson);const id=args.templateId||crypto.randomUUID();if(id==='standard_meeting')throw new Error('Use a new ID for a custom template.');await write('templates',id,data);return id;}
 case 'api_delete_custom_template':if(args.templateId==='standard_meeting')throw new Error('Built-in template cannot be deleted.');await request(path('templates',args.templateId),'DELETE');return;
 case 'api_is_custom_template':return !!await read('templates',args.templateId);
 case 'attachment_batch':{const ids=Array.from(new Set<string>(args.ids??[]));if(ids.length>100)throw new Error('Select at most 100 attachments.');for(const id of ids){if(!['index','delete'].includes(args.action))throw new Error('Invalid attachment action.');await request(`api/v1/assets/${id}/index`,args.action==='delete'?'DELETE':'POST');}return;}
 case 'set_attachment_selection':for(const id of args.ids??[])await request(`api/v1/assets/${id}/selection`,'POST',{included:!!args.included});return;
 case 'get_embedding_settings':{const models=await request<any>('api/v1/model-settings');return {provider:models.embed?'remote':'disabled',remoteModel:models.embed?.model??'',semanticSearchEnabled:!!models.embed,defaultSearchMode:models.embed?'hybrid':'keyword',autoIndexAfterProcessing:true,dimensions:0,maxContext:2048};}
 case 'api_get_meeting_translations':case 'list_meeting_translations':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);const texts=new Map(m.content.transcripts.map(t=>[String(t.id),String(t.transcript??t.text??'')]));return Object.values((m.content.metadata as any)?.translations??{}).filter((t:any)=>Object.keys(t.sourceTexts??{}).length===texts.size&&Object.entries(t.sourceTexts??{}).every(([id,text])=>texts.get(id)===text));}
 case 'api_translate_meeting_transcript':{const m=await request<ServerMeeting>(`api/v1/meetings/${args.meetingId}`);const job=await request<any>(`api/v1/meetings/${m.id}/jobs`,'POST',{kind:'translation',revision:m.revision,targetLanguage:args.targetLanguage});for(let i=0;i<900;i++){await new Promise(r=>setTimeout(r,2000));const jobs=await request<any[]>('api/v1/jobs');const current=jobs.find(j=>j.id===job.id);if(current?.state==='done'){const ready=await request<ServerMeeting>(`api/v1/meetings/${m.id}`);return (ready.content.metadata as any)?.translations?.[args.targetLanguage];}if(current&&['failed','canceled'].includes(current.state))throw new Error(current.error??'Translation canceled');}throw new Error('Translation continues on the server. Reopen the meeting to check it.');}
 }
 throw new Error(`Unknown server workspace command: ${command}`);
}
