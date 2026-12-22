export function formatMB(bytes:number){return `${(Math.max(0,bytes)/1_000_000).toFixed(2)} MB`;}
export function activityPriority(status:string){return ['running','cancelling','cancel_requested','pause_requested'].includes(status)?0:status==='queued'?1:status==='paused'?2:3;}
export function showsProgress(status:string){return ['running','cancelling','cancel_requested','pause_requested'].includes(status);}
