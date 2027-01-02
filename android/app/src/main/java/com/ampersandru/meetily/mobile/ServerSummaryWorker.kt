package com.ampersandru.meetily.mobile
import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
import java.security.MessageDigest
object TranscriptSnapshot{
 fun hash(rows:JSONArray)=MessageDigest.getInstance("SHA-256").digest(rows.toString().toByteArray()).joinToString(""){"%02x".format(it)}
 fun apply(current:JSONObject,result:JSONObject,expectedHash:String):JSONObject{
  require(expectedHash==result.optString("source_hash")&&expectedHash==hash(current.optJSONArray("transcripts")?:JSONArray())){"Transcript changed. Generate the summary again."}
  val next=JSONObject(current.toString()).put("summary",result.opt("summary")?:JSONObject.NULL)
  val metadata=next.optJSONObject("metadata")?:JSONObject();val generated=result.optJSONObject("metadata")?:JSONObject()
  for(key in listOf("summary_preview","generated_title","action_items"))if(generated.has(key))metadata.put(key,generated.get(key))
  next.put("metadata",metadata)
  val title=result.optString("title").takeIf{it.isNotBlank()&&it!="null"}
  if(title!=null&&(next.optString("title")=="New meeting"||next.optBoolean("ai_title"))){next.put("title",title).put("ai_title",true)}
  return next
 }
 fun applyActions(current:JSONObject,result:JSONObject,expectedHash:String):JSONObject{
  require(expectedHash==result.optString("source_hash")&&expectedHash==hash(current.optJSONArray("transcripts")?:JSONArray())){"Transcript changed. Recreate actions again."}
  val next=JSONObject(current.toString());val meta=next.optJSONObject("metadata")?:JSONObject()
  meta.put("action_items",result.getJSONObject("metadata").getJSONArray("action_items"));return next.put("metadata",meta)
 }

}
class ServerSummaryWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  try{
   val session=Vault(applicationContext).load()?:error("Sign in to use the server LLM")
   require(inputData.getString("destination")==ServerSync.scope(session)){"Sign into the original summary account"}
   val store=Store(applicationContext);val folder=store.folder(inputData.getString("id")?:error("Missing meeting"))
   val data=store.read(folder);val rows=data.optJSONArray("transcripts")?:error("Transcribe this meeting first");require(rows.length()>0)
   require(!data.has("transcription_complete")||data.optBoolean("transcription_complete")){"Complete saved-audio transcription before summarizing"}
   val hash=TranscriptSnapshot.hash(rows)
   setProgress(workDataOf("message" to "Sending transcript to server LLM · audio stays on phone"))
   val result=try{Api(session).json("api/v1/mobile/summary","POST",JSONObject().put("transcripts",TimedWords.normalize(rows)).put("metadata",data.optJSONObject("metadata")?:JSONObject()).put("source_hash",hash))}
   catch(t:Throwable){if(t.message?.contains("(404)")==true)error("Update the server for transcript-only summaries. No audio was uploaded.");throw t}
   require(Vault(applicationContext).load()?.let{ServerSync.scope(it)}==ServerSync.scope(session)){"Account changed before summary completed"}
   store.update(folder){current->
    if(inputData.getBoolean("actions_only",false))TranscriptSnapshot.applyActions(current,result,hash)
    else TranscriptSnapshot.apply(current,result,hash)
   }
   Result.success(workDataOf("message" to if(inputData.getBoolean("actions_only",false))"Action items saved · audio stayed on phone"else "Summary and title saved · audio stayed on phone"))
  }catch(t:Throwable){Result.failure(workDataOf("message" to (t.message?:"Server summary failed")))}
 }
}
