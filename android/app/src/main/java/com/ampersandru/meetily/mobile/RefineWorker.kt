package com.ampersandru.meetily.mobile
import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
import java.io.*

class RefineWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params) {
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  val folder=Store(applicationContext).folder(inputData.getString("id")?:return@withContext Result.failure())
  val store=Store(applicationContext)
  if(!NativeJobs.slot.tryAcquire())return@withContext Result.retry()
  var engine:SpeechEngine?=null
  val engineId=inputData.getString("engine")?:"tinyasr"
  try{
   check(!RecordingService.current.value.running){"Stop recording before refining"}
   val data=store.read(folder)
   require(!data.optBoolean("uploaded")&&!File(folder,"upload.json").exists()){"Already queued for server. Refine the saved server meeting instead."}
   engine=SpeechEngine.open(applicationContext,engineId,inputData.getString("language")?:"en")
   val rows=JSONArray()
   fun add(raw:String){
    val events=JSONArray(raw)
    for(i in 0 until events.length()){
     val e=events.getJSONObject(i);if(e.optString("type")!="commit")continue
     val words=e.optJSONArray("words")?:continue
     if(words.length()==0)continue
     val row=JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("speaker",data.optString("source","Microphone")).put("transcript",(0 until words.length()).joinToString(" "){words.getJSONObject(it).optString("text")}).put("audio_start_time",words.getJSONObject(0).optDouble("start")).put("audio_end_time",words.getJSONObject(words.length()-1).optDouble("end")).put("words",words)
     if(data.optBoolean("include_mic"))row.put("source",SourceAudio.source(data.optJSONArray("source_activity")?:JSONArray(),row.optDouble("audio_start_time"),row.optDouble("audio_end_time")))
     rows.put(row)
    }
   }
   RandomAccessFile(File(folder,"audio.wav"),"r").use{input->
    input.seek(44);val bytes=ByteArray(6400)
    while(input.filePointer<input.length()){
     if(isStopped)return@withContext Result.retry()
     val n=input.read(bytes);if(n<0)break
     val pcm=FloatArray(n/2){i->((bytes[i*2].toInt() and 255) or (bytes[i*2+1].toInt() shl 8)).toShort()/32768f}
     add(engine!!.push(pcm))
     setProgress(workDataOf("message" to ("Transcribing "+100*input.filePointer/input.length()+"%")))
    }
   }
   add(engine!!.finish())
   // Preserve the old transcript if the model rejects a later chunk.
   if(rows.length()==0)error("No speech recognized. Existing transcript kept.")
   File(folder,"transcript-before-refine.json").writeText(data.optJSONArray("transcripts")?.toString()?:"[]")
   SpeakerNames.project(rows,data.optJSONArray("transcripts")?:JSONArray())
   data.put("transcripts",rows).put("transcription_complete",true).put("engine",engineId);store.write(folder,data)
   Result.success()
  }catch(t:Throwable){Result.failure(workDataOf("message" to (t.message?:"Transcription failed")))}
  finally{try{engine?.close()}finally{NativeJobs.slot.release()}}
 }
}
