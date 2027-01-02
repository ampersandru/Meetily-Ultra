package com.ampersandru.meetily.mobile
import android.content.Context
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.Executors
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicBoolean
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType
import org.json.*

/** One bounded network request at a time; no HTTP or model work on capture/ASR. */
class LiveVoiceMatcher(private val context:Context,private val session:Session,private val status:(String)->Unit){
 private val executor=Executors.newSingleThreadExecutor()
 private val busy=AtomicBoolean(false);private val closed=AtomicBoolean(false)
 private val replies=ConcurrentLinkedQueue<Pair<String,JSONObject>>()
 private val attempts=mutableMapOf<String,Pair<Int,Long>>()
 fun submit(rows:JSONArray,audio:File,published:Long){
  if(closed.get()||busy.get())return
  val now=android.os.SystemClock.elapsedRealtime()
  val candidates=(0 until rows.length()).map{rows.getJSONObject(it)}
  val row=candidates.firstOrNull{r->
   val label=r.optString("speaker");val prior=attempts[label]
   val a=r.optDouble("audio_start_time");val b=r.optDouble("audio_end_time")
   label.matches(Regex("Speaker [1-8]"))&&r.optString("person_id").isBlank()&&!r.optString("speaker_assignment").startsWith("manual")&&
    a.isFinite()&&b.isFinite()&&a>=0&&b-a>=4&&b*16000<=published&&
    (prior==null||prior.first<3&&now-prior.second>=60000)&&
    candidates.none{it!==r&&it.optDouble("audio_start_time",Double.POSITIVE_INFINITY)<b&&it.optDouble("audio_end_time",0.0)>a}
  }?:return
  if(!busy.compareAndSet(false,true))return
  val label=row.getString("speaker");attempts[label]=(attempts[label]?.first?:0)+1 to now
  val start=(row.getDouble("audio_start_time")*16000).toLong();val count=((minOf(12.0,row.getDouble("audio_end_time")-row.getDouble("audio_start_time")))*16000).toLong()
  try{executor.execute{
   try{
    require(Vault(context).load()?.let{ServerSync.scope(it)}==ServerSync.scope(session)){"Server account changed"}
    val bytes=ByteArray((count*2).toInt());RandomAccessFile(audio,"r").use{it.seek(44+start*2);it.readFully(bytes)}
    val wav=ByteBuffer.allocate(44+bytes.size).order(ByteOrder.LITTLE_ENDIAN)
    wav.put("RIFF".toByteArray()).putInt(36+bytes.size).put("WAVEfmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(16000).putInt(32000).putShort(2).putShort(16).put("data".toByteArray()).putInt(bytes.size).put(bytes)
    val result=Api(session).execute("api/v1/mobile/voice-match","POST",wav.array().toRequestBody("audio/wav".toMediaType())).use{JSONObject(it.body!!.string())}
    if(!closed.get()&&Vault(context).load()?.let{ServerSync.scope(it)}==ServerSync.scope(session)){
     if(result.optBoolean("matched")){replies.add(label to result.put("_voice_start",row.getDouble("audio_start_time")).put("_voice_end",row.getDouble("audio_end_time")));status("Server voice profiles · matched "+result.optString("name"))}
     else status("Server voice profiles · "+result.optString("reason","no confident match").replace('_',' '))
    }
   }catch(t:Throwable){if(!closed.get())status("Server voice matching: "+(t.message?:"unavailable"))}
   finally{busy.set(false)}
  }}catch(_:java.util.concurrent.RejectedExecutionException){busy.set(false)}
 }
 fun drain(labels:VoiceLabels):Boolean{var changed=false;while(true){val reply=replies.poll()?:break;labels.vote(reply.first,reply.second);changed=true};return changed}
 fun close(){closed.set(true);executor.shutdownNow();replies.clear()}
}
