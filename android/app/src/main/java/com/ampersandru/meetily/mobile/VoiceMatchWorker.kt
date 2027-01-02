package com.ampersandru.meetily.mobile
import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType
import org.json.*
import java.io.*
class VoiceMatchWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  try{
   val session=Vault(applicationContext).load()?:error("Sign in for server voice matching")
   require(inputData.getString("destination")==ServerSync.scope(session)){"Sign into the original voice-matching account"}
   val store=Store(applicationContext);val folder=store.folder(inputData.getString("id")?:error("Missing meeting"));val data=store.read(folder)
   require(!File(folder,"upload.json").exists()){"Open the server meeting to match transferred audio"}
   val rows=data.optJSONArray("transcripts")?:error("Transcribe and diarize first");val hash=TranscriptSnapshot.hash(rows)
   val names=(0 until rows.length()).map{rows.getJSONObject(it).optString("speaker")}.filter{it.matches(Regex("Speaker [1-8]"))}.distinct()
   val matched=mutableMapOf<String,JSONObject>()
   for(name in names){
    val candidates=(0 until rows.length()).map{rows.getJSONObject(it)}.filter{r->
     val a=r.optDouble("audio_start_time",Double.NaN);val b=r.optDouble("audio_end_time",Double.NaN)
     r.optString("speaker")==name&&!r.optString("speaker_assignment").startsWith("manual")&&r.optString("person_id").isBlank()&&r.optString("personId").isBlank()&&a.isFinite()&&b.isFinite()&&a>=0&&b-a>=4&&(0 until rows.length()).none{i->val other=rows.getJSONObject(i);other!==r&&other.optDouble("audio_start_time",Double.POSITIVE_INFINITY)<b&&other.optDouble("audio_end_time",0.0)>a}
    }.take(3)
    val results=mutableListOf<JSONObject>()
    for(row in candidates){
     if(isStopped)error("Voice matching interrupted")
     val start=(row.getDouble("audio_start_time")*16000).toLong();val count=(minOf(15.0,row.getDouble("audio_end_time")-row.getDouble("audio_start_time"))*16000).toLong()
     val clip=File.createTempFile("voice-",".wav",applicationContext.cacheDir)
     try{
      val bytes=ByteArray((count*2).toInt());RandomAccessFile(File(folder,"audio.wav"),"r").use{input->require(44+(start+count)*2<=input.length());input.seek(44+start*2);input.readFully(bytes)}
      Wav.header(clip,count*2);RandomAccessFile(clip,"rw").use{it.seek(44);it.write(bytes)}
      setProgress(workDataOf("message" to "Matching "+name+" against server profiles"))
      val result=Api(session).execute("api/v1/mobile/voice-match","POST",clip.readBytes().toRequestBody("audio/wav".toMediaType())).use{JSONObject(it.body!!.string())}
      results.add(result)
     }finally{clip.delete()}
    }
    if(results.isNotEmpty()&&results.all{it.optBoolean("matched")}&&results.map{it.optString("person_id")}.distinct().size==1)matched[name]=results.first()
   }
   require(Vault(applicationContext).load()?.let{ServerSync.scope(it)}==ServerSync.scope(session)){"Account changed"}
   store.update(folder){current->
    require(TranscriptSnapshot.hash(current.optJSONArray("transcripts")?:JSONArray())==hash){"Transcript changed. Match voices again."}
    val transcripts=current.getJSONArray("transcripts")
    for(i in 0 until transcripts.length()){val row=transcripts.getJSONObject(i);if(row.optString("speaker_assignment").startsWith("manual")||row.optString("person_id").isNotBlank()||row.optString("personId").isNotBlank())continue;matched[row.optString("speaker")]?.let{person->row.put("speaker",person.getString("name")).put("person_id",person.getString("person_id")).put("speaker_assignment","server_voice_match_unconfirmed")}}
    current
   }
   Result.success(workDataOf("message" to ("Matched "+matched.size+" speakers · profiles stayed on server")))
  }catch(t:Throwable){Result.failure(workDataOf("message" to (t.message?:"Voice matching failed")))}
 }
}
