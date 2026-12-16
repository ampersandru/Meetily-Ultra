/** One automatic attempt per recording. A false result is a failed attempt,
 * not permission to retry on the next React render. Manual Generate stays usable. */
const pending=new Map<string,Promise<boolean>>();
export function attemptAutomaticSummary(meetingId:string,generate:()=>Promise<boolean>,serverOwned=false):Promise<boolean>{
 const current=pending.get(meetingId);if(current)return current;
 const key=`post-call-summary-started:${meetingId}`;
 if(sessionStorage.getItem(key))return Promise.resolve(false);
 if(serverOwned){sessionStorage.setItem(key,'server');return Promise.resolve(false);}
 sessionStorage.setItem(key,'attempting');
 const attempt=Promise.resolve().then(generate).then(accepted=>{sessionStorage.setItem(key,accepted?'started':'failed');return accepted;},error=>{sessionStorage.setItem(key,'failed');throw error;}).finally(()=>{if(pending.get(meetingId)===attempt)pending.delete(meetingId);});
 pending.set(meetingId,attempt);return attempt;
}
