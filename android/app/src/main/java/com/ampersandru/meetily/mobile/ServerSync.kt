package com.ampersandru.meetily.mobile
import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
object ServerSync{
 fun scope(session:Session)=session.address+"|"+session.user
 fun merge(local:JSONObject,server:JSONObject):JSONObject{
  val next=JSONObject(local.toString());val content=server.optJSONObject("content")?:JSONObject()
  val metadata=next.optJSONObject("metadata")?:JSONObject()
  val remote=content.optJSONObject("metadata")?:JSONObject()
  for(key in listOf("summary_preview","generated_title","action_items"))if(remote.has(key))metadata.put(key,remote.get(key))
  next.put("metadata",metadata)
  next.put("title",server.optString("title",local.optString("title"))).put("summary",content.opt("summary")?:JSONObject.NULL).put("server_snapshot",server).put("server_revision",server.optLong("revision"))
  return next
 }
 fun queue(context:Context,id:String){
  val work=OneTimeWorkRequestBuilder<ServerSyncWorker>().addTag("meetily").setInputData(workDataOf("id" to id)).setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).build()
  WorkManager.getInstance(context).enqueueUniqueWork("sync-"+id,ExistingWorkPolicy.KEEP,work)
 }
}
class ServerSyncWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  try{
   val session=Vault(applicationContext).load()?:return@withContext Result.retry()
   val store=Store(applicationContext);val folder=store.folder(inputData.getString("id")?:error("Missing meeting"))
   val data=store.read(folder);require(data.optString("destination")==ServerSync.scope(session)){"Sign into the original server account"}
   val api=Api(session);val meeting=api.json("api/v1/meetings/"+data.getString("remote"))
   store.update(folder){current->require(current.optString("destination")==ServerSync.scope(session));ServerSync.merge(current,meeting)}
   val jobs=JSONArray(api.raw("api/v1/jobs"))
   val pending=(0 until jobs.length()).map{jobs.getJSONObject(it)}.any{it.optString("meeting_id")==data.getString("remote")&&it.optString("state") in listOf("queued","running")}
   if(pending&&runAttemptCount<12)Result.retry()else Result.success()
  }catch(t:Throwable){if(runAttemptCount<12)Result.retry()else Result.failure(workDataOf("message" to (t.message?:"Server refresh failed")))}
 }
}
