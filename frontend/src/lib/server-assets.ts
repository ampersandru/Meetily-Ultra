/** Recording recovery sidecars are not user attachments. Preserve explicitly
 * attached files with the same display name (their keys start with attachment:). */
const sidecars=new Set(['metadata.json','transcript.json','transcripts.json','transcript.txt']);
export function isInternalMeetingAsset(asset:{kind?:string;key?:string;name?:string}){
 return asset.kind==='recording_metadata'||(sidecars.has(asset.name?.toLowerCase()??'')&&asset.key===asset.name);
}
