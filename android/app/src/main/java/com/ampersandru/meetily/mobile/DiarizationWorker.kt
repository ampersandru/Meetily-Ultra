package com.ampersandru.meetily.mobile

import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.*
import java.io.File
import java.io.RandomAccessFile

class NemotronNative {
 companion object{init{System.loadLibrary("meetily_cohere")}}
 external fun open(path:String,live:Boolean=false,fast:Boolean=false):Long
 external fun snapshot(handle:Long):String
 external fun feed(handle:Long,pcm:FloatArray)
 external fun finish(handle:Long):String
 external fun close(handle:Long)
}
class DiarizationWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  if(!NativeJobs.slot.tryAcquire())return@withContext Result.retry()
  var engine:NemotronNative?=null;var handle=0L
  try{
   check(!RecordingService.current.value.running){"Stop recording before identifying speakers"}
   check(EngineModels.ready(applicationContext,"nemotron")){"Download Nemotron first"}
   val store=Store(applicationContext)
   val folder=store.folder(inputData.getString("id")?:error("Missing meeting"))
   val data=store.read(folder)
   require(!data.optBoolean("uploaded")&&!File(folder,"upload.json").exists()){"Speaker updates must run before transfer"}
   val rows=data.optJSONArray("transcripts")?:error("Transcribe this meeting first")
   require(rows.length()>0){"Transcribe this meeting first"}
   engine=NemotronNative();handle=engine!!.open(File(applicationContext.filesDir,"models/nemotron/model.gguf").path)
   RandomAccessFile(File(folder,"audio.wav"),"r").use{audio->
    audio.seek(44);val bytes=ByteArray(32000)
    while(audio.filePointer<audio.length()){
     if(isStopped)return@withContext Result.retry()
     val n=audio.read(bytes);if(n<0)break
     engine!!.feed(handle,FloatArray(n/2){i->((bytes[i*2].toInt()and 255)or(bytes[i*2+1].toInt()shl 8)).toShort()/32768f})
     setProgress(workDataOf("message" to "Identifying speakers · "+(audio.filePointer*100/audio.length())+"%"))
    }
   }
   val result=JSONArray(engine!!.finish(handle))
   val turns=(0 until result.length()).map{val s=result.getJSONObject(it);SpeakerTurn(s.getDouble("start"),s.getDouble("end"),s.getInt("speaker"))}
   File(folder,"transcript-before-speakers.json").writeText(rows.toString())
   // The transcript text, IDs, word times and annotation targets stay unchanged.
   // A numbered diarization channel is never treated as a contact identity.
   for(i in 0 until rows.length()){
    val row=rows.getJSONObject(i)
    val source=row.optString("speaker",data.optString("source","Microphone"))
    val label=TurnAttribution.label(row.optDouble("audio_start_time",Double.NaN),row.optDouble("audio_end_time",Double.NaN),source,turns)
    row.put("source",row.optString("source",data.optString("source","Microphone"))).put("speaker",label)
   }
   data.put("transcripts",rows).put("speaker_turns",JSONArray().also{out->turns.forEach{out.put(JSONObject().put("start",it.start).put("end",it.end).put("speaker","Speaker "+it.speaker))}}).put("diarization_model","Nemotron-3-Diarization-Q8_0")
   store.write(folder,data)
   Result.success(workDataOf("message" to "Speaker separation saved"))
  }catch(t:Throwable){Result.failure(workDataOf("message" to (t.message?:"Speaker separation failed. Existing labels kept.")))}
  finally{try{if(handle!=0L)engine?.close(handle)}finally{NativeJobs.slot.release()}}
 }
}
