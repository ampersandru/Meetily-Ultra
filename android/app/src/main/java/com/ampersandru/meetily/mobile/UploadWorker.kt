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
   val session=Vault(applicationContext).load()?:error("Sign in to resume upload")
   val data=store.read(folder)
   val api=Api(session)
   val bound=data.getString("destination")
   require(bound==session.address+"|"+session.user){"Sign into the original upload account"}
   val audio=File(folder,"audio.wav")
   var checkpoint=File(folder,"upload.json")
   val manifest=if(checkpoint.exists())JSONObject(checkpoint.readText())else{
    val hash=audio.inputStream().use{stream->val digest=MessageDigest.getInstance("SHA-256");val block=ByteArray(65536);while(true){val n=stream.read(block);if(n<0)break;digest.update(block,0,n)};digest.digest().joinToString(""){"%02x".format(it)}}
    val hasTranscript=data.optBoolean("transcription_complete")&&data.optJSONArray("transcripts")?.length()?.let{it>0}==true
    JSONObject().put("recording_id","android:"+id).put("title",data.getString("title")).put("created_at",data.getString("created")).put("duration_seconds",data.optLong("samples")/16000.0)
     .put("content",JSONObject().put("transcripts",data.optJSONArray("transcripts")?:JSONArray()).put("metadata",JSONObject().put("remote_post",!hasTranscript).put("remote_summary",true).put("remote_index",true).put("source","android").put("title_manual",data.getString("title")!="New meeting").put("annotations",data.optJSONArray("annotations")?:JSONArray()).put("recorded_speaker_turns",data.optJSONArray("speaker_turns")?:JSONArray())).put("notes",JSONObject.NULL).put("summary",JSONObject.NULL))
     .put("assets",JSONArray().put(JSONObject().put("key","audio").put("name","audio.wav").put("kind","audio").put("size",audio.length()).put("sha256",hash)))
     .also{val atomic=android.util.AtomicFile(checkpoint);val out=atomic.startWrite();try{out.write(it.toString().toByteArray());atomic.finishWrite(out)}catch(t:Throwable){atomic.failWrite(out);throw t}}
   }
   val meeting=api.json("api/v1/meetings","POST",manifest);val remote=meeting.getString("id")
   val asset=meeting.getJSONArray("assets").getJSONObject(0);val aid=asset.getString("id")
   if(!asset.optBoolean("complete")){
    var offset=asset.optLong("offset")
    RandomAccessFile(audio,"r").use{f->
     f.seek(offset);val block=ByteArray(256*1024)
     while(offset<audio.length()){
      if(isStopped)return@withContext Result.retry()
      val n=f.read(block);require(n>0)
      val reply=api.execute("api/v1/assets/$aid/chunks?offset=$offset","PUT",block.copyOf(n).toRequestBody("application/octet-stream".toMediaType())).use{JSONObject(it.body!!.string())}
      offset=reply.getLong("offset");setProgress(workDataOf("message" to "Uploading "+(100*offset/audio.length())+"%"))
     }
    }
    api.json("api/v1/assets/$aid/finalize","POST")
   }
   val saved=api.json("api/v1/meetings/$remote/finalize","POST")
   val verified=saved.getJSONArray("assets").getJSONObject(0)
   require(verified.getBoolean("complete")&&verified.getString("sha256")==manifest.getJSONArray("assets").getJSONObject(0).getString("sha256")&&verified.getLong("size")==audio.length()){"Transfer verification failed"}
   data.put("remote",remote).put("uploaded",true).remove("upload_error");store.write(folder,data)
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
