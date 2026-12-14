export type AttachmentDropTarget = {meetingId:string;groupId:null;kind:"meeting"}|{meetingId:null;groupId:string;kind:"group"};
export function attachmentDropTarget(pathname:string,search:string):AttachmentDropTarget|null {
  const route=pathname.replace(/\/index\.html$/, "").replace(/\.html$/, "").replace(/\/$/, "");
  const id=new URLSearchParams(search).get("id")?.trim();
  if(!id)return null;
  if(route==="/meeting-details")return {meetingId:id,groupId:null,kind:"meeting"};
  if(route==="/groups")return {meetingId:null,groupId:id,kind:"group"};
  return null;
}
export async function routeFileDrop(paths:string[],location:{pathname:string;search:string},attach:(target:AttachmentDropTarget,paths:string[])=>Promise<void>,importRecordings:(paths:string[])=>void):Promise<void>{
  if(!paths.length)return;
  const target=attachmentDropTarget(location.pathname,location.search);
  // Resolve the owner at drop time, not when a persistent root listener mounts.
  // Failed attachment uploads must never fall through to creating a meeting.
  if(target)await attach(target,paths);else importRecordings(paths);
}

export function attachmentDropHref(target:AttachmentDropTarget,location:{pathname:string;search:string}):string|null {
  const current=attachmentDropTarget(location.pathname,location.search);
  if(target.kind!=="meeting"||current?.meetingId!==target.meetingId)return null;
  const params=new URLSearchParams(location.search);params.set("section","attachments");
  return `${location.pathname}?${params}`;
}
