package com.ampersandru.meetily.mobile
import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
import java.io.File
class CleanupWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  try{
   val session=Vault(applicationContext).load()?:error("Sign in to verify local cleanup")
   val store=Store(applicationContext);val id=inputData.getString("id")?:error("Missing meeting");val folder=store.folder(id);val data=store.read(folder)
   require(!(RecordingService.current.value.running&&RecordingService.current.value.id==id)){"Meeting is still processing"}
   require(data.optBoolean("uploaded")&&data.optString("destination")==ServerSync.scope(session)){"Original verified server account required"}
   val transfers=WorkManager.getInstance(applicationContext).getWorkInfosForUniqueWork("meeting-"+id).get()
   if(transfers.any{!it.state.isFinished&&UploadWorker::class.java.name in it.tags})return@withContext Result.retry()
   val manifest=JSONObject(File(folder,"upload.json").readText());val key=TranscriptSnapshot.hash(JSONArray().put(manifest))
   val server=Api(session).json("api/v1/meetings/"+data.getString("remote"))
   val automatic=inputData.getBoolean("automatic",false)
   val audio=inputData.getBoolean("audio",false)&&(!automatic||Transfers.deleteAudio(applicationContext))
   val attachments=inputData.getBoolean("attachments",false)&&(!automatic||Transfers.deleteAttachments(applicationContext))
   if(!audio&&!attachments)return@withContext Result.success(workDataOf("message" to "Cleanup disabled · local media kept"))
   val count=MediaCleanup.remove(folder,manifest,server,audio,attachments,data.optString("cleanup_plan_hash")==key,
    checkpoint={store.update(folder){it.put("cleanup_plan_hash",key)}},
    authorized={!isStopped&&Vault(applicationContext).load()?.let{ServerSync.scope(it)}==ServerSync.scope(session)})
   store.update(folder){if(audio)it.put("local_audio_removed",true);if(attachments)it.put("local_attachments_removed",true);it.remove("cleanup_error");it}
   Result.success(workDataOf("message" to ("Verified server media · removed "+count+" local files")))
  }catch(t:Throwable){Result.failure(workDataOf("message" to (t.message?:"Local cleanup failed; remaining files kept")))}
 }
 companion object{
  fun queue(context:Context,id:String,audio:Boolean,attachments:Boolean,afterUpload:Boolean=false){
   if(!audio&&!attachments)return
   val task=OneTimeWorkRequestBuilder<CleanupWorker>().addTag("meetily").setInputData(workDataOf("id" to id,"audio" to audio,"attachments" to attachments,"automatic" to afterUpload)).setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).build()
   // Appending to upload's durable chain prevents cleanup racing an upload retry.
   WorkManager.getInstance(context).enqueueUniqueWork(if(afterUpload)"meeting-"+id else "cleanup-"+id,if(afterUpload)ExistingWorkPolicy.APPEND else ExistingWorkPolicy.KEEP,task)
  }
 }
}
