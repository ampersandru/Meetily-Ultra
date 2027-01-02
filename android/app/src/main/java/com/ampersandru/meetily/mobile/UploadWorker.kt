package com.ampersandru.meetily.mobile

import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType
import java.io.RandomAccessFile
import java.security.MessageDigest
import java.io.File

class UploadWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params) {
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  val id=inputData.getString("id")?:return@withContext Result.failure()
  val store=Store(applicationContext);val folder=store.folder(id)
  try {
   if(inputData.getBoolean("automatic",false)&&Transfers.wifi(applicationContext)&&!Transfers.connectedWifi(applicationContext))return@withContext Result.retry()
   val session=Vault(applicationContext).load()?:error("Sign in to resume upload")
   val data=store.read(folder)
   val api=Api(session)
   val bound=data.getString("destination")
   require(bound==session.address+"|"+session.user){"Sign into the original upload account"}
   val audio=File(folder,"audio.wav")
   var checkpoint=File(folder,"upload.json")
   val manifest=synchronized(MeetingPhotos.lock){if(checkpoint.exists())JSONObject(checkpoint.readText())else{
    val hash=audio.inputStream().use{stream->val digest=MessageDigest.getInstance("SHA-256");val block=ByteArray(65536);while(true){val n=stream.read(block);if(n<0)break;digest.update(block,0,n)};digest.digest().joinToString(""){"%02x".format(it)}}
    val hasTranscript=data.optBoolean("transcription_complete")&&data.optJSONArray("transcripts")?.length()?.let{it>0}==true
    JSONObject().put("recording_id","android:"+id).put("title",data.getString("title")).put("created_at",data.getString("created")).put("duration_seconds",data.optLong("samples")/16000.0)
     .put("content",JSONObject().put("transcripts",TimedWords.normalize(data.optJSONArray("transcripts")?:JSONArray())).put("metadata",JSONObject((data.optJSONObject("metadata")?:JSONObject()).toString()).put("remote_post",data.optString("post_target")=="server"||!hasTranscript).put("remote_summary",data.optString("summary_target","server")=="server").put("remote_index",true).put("source","android").put("title_manual",data.getString("title")!="New meeting").put("annotations",data.optJSONArray("annotations")?:JSONArray()).put("recorded_speaker_turns",data.optJSONArray("speaker_turns")?:JSONArray()).put("source_activity",data.optJSONArray("source_activity")?:JSONArray()).put("include_mic",data.optBoolean("include_mic")).put("mic_gap_samples",data.optLong("mic_gap_samples")).put("microphone_events",data.optJSONArray("microphone_events")?:JSONArray())).put("notes",JSONObject.NULL).put("summary",data.opt("summary")?:JSONObject.NULL))
     .put("assets",JSONArray().put(JSONObject().put("key","audio").put("name","audio.wav").put("kind","audio").put("size",audio.length()).put("sha256",hash)).also{assets->
      if(data.optBoolean("include_mic"))for((key,name)in listOf("system" to "system.wav","microphone" to "microphone.wav")){
       val track=File(folder,name);require(track.isFile&&track.length()>=44){"Missing source track"}
       assets.put(JSONObject().put("key",key).put("name",name).put("kind",key).put("size",track.length()).put("sha256",MediaCleanup.digest(track)))
      }
      val photos=MeetingPhotos.list(folder)
      for(i in 0 until photos.length()){
       val photo=JSONObject(photos.getJSONObject(i).toString());val file=File(folder,photo.getString("name"))
       val md=MessageDigest.getInstance("SHA-256");file.inputStream().use{input->val buf=ByteArray(65536);while(true){val n=input.read(buf);if(n<0)break;md.update(buf,0,n)}}
       assets.put(photo.put("size",file.length()).put("sha256",md.digest().joinToString(""){"%02x".format(it)}))
      }
     })
     .also{val atomic=android.util.AtomicFile(checkpoint);val out=atomic.startWrite();try{out.write(it.toString().toByteArray());atomic.finishWrite(out)}catch(t:Throwable){atomic.failWrite(out);throw t}}
   }
   }
   val meeting=api.json("api/v1/meetings","POST",manifest);val remote=meeting.getString("id")
   val plans=manifest.getJSONArray("assets")
   val remoteAssets=meeting.getJSONArray("assets")
   for(i in 0 until plans.length()){
    val plan=plans.getJSONObject(i)
    val asset=(0 until remoteAssets.length()).map{remoteAssets.getJSONObject(it)}.single{it.getString("key")==plan.getString("key")}
    val file=File(folder,plan.getString("name"));require(file.length()==plan.getLong("size")){"Local asset changed"}
    val aid=asset.getString("id")
    if(!asset.optBoolean("complete")){
     var offset=asset.optLong("offset");require(offset in 0..file.length())
     RandomAccessFile(file,"r").use{f->
      f.seek(offset);val block=ByteArray(256*1024)
      while(offset<file.length()){
       if(isStopped)return@withContext Result.retry()
       val n=f.read(block);require(n>0)
       val reply=api.execute("api/v1/assets/$aid/chunks?offset=$offset","PUT",block.copyOf(n).toRequestBody("application/octet-stream".toMediaType())).use{JSONObject(it.body!!.string())}
       val next=reply.getLong("offset");require(next==offset+n){"Unexpected upload offset"};offset=next
       setProgress(workDataOf("message" to "Uploading "+plan.getString("name")+" · "+(100*offset/file.length())+"%"))
      }
     }
     api.json("api/v1/assets/$aid/finalize","POST")
    }
   }
   val savedMeeting=api.json("api/v1/meetings/$remote/finalize","POST")
   MediaCleanup.verify(manifest,savedMeeting)
   store.update(folder){val next=ServerSync.merge(it,savedMeeting);next.put("remote",remote).put("uploaded",true).remove("upload_error");next}
   ServerSync.queue(applicationContext,id)
   CleanupWorker.queue(applicationContext,id,Transfers.deleteAudio(applicationContext),Transfers.deleteAttachments(applicationContext),true)
   Result.success(workDataOf("message" to "Verified on server"))
  }catch(t:Throwable){
   try{val data=store.read(folder);data.put("upload_error",t.message?:"Upload failed");store.write(folder,data)}catch(_:Throwable){}
   if(runAttemptCount<5)Result.retry() else Result.failure(workDataOf("message" to (t.message?:"Upload failed")))
  }
 }
 companion object {
  fun queue(context:Context,id:String){
   val task=OneTimeWorkRequestBuilder<UploadWorker>().addTag("meetily").setInputData(workDataOf("id" to id)).setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).setBackoffCriteria(BackoffPolicy.EXPONENTIAL,30,java.util.concurrent.TimeUnit.SECONDS).build()
   WorkManager.getInstance(context).enqueueUniqueWork("meeting-"+id,ExistingWorkPolicy.KEEP,task)
  }
 }
}
