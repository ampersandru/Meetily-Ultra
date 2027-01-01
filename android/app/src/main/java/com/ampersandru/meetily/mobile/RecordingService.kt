package com.ampersandru.meetily.mobile

import android.app.*
import android.Manifest
import android.content.pm.PackageManager
import android.content.*
import android.content.pm.ServiceInfo
import android.media.*
import android.media.projection.*
import android.os.*
import kotlinx.coroutines.flow.MutableStateFlow
import android.os.Process
import org.json.*
import java.io.*
import java.util.concurrent.*
import java.util.concurrent.atomic.AtomicBoolean

data class RecordingState(val id:String="",val running:Boolean=false,val text:String="",val partial:String="",val seconds:Double=0.0,val message:String="Ready",val level:Float=0f)

class RecordingService:Service() {
 companion object {
  val current=MutableStateFlow(RecordingState())
  const val STOP="stop"
  const val BOOKMARK="bookmark"
 }
 private val stopping=AtomicBoolean(false)
 private var thread:Thread?=null
 private val markers=ConcurrentLinkedQueue<Double>()
 private var projection:MediaProjection?=null
 private var capture:AudioRecord?=null
 private var wake:PowerManager.WakeLock?=null
 override fun onBind(intent:Intent?)=null
 override fun onStartCommand(intent:Intent?,flags:Int,startId:Int):Int {
  if(intent?.action==BOOKMARK){markers.add(current.value.seconds);return START_NOT_STICKY}
  if(intent?.action==STOP){stopping.set(true);return START_NOT_STICKY}
  if(thread!=null)return START_NOT_STICKY
  val playback=intent?.getBooleanExtra("playback",false)==true
  val manager=getSystemService(NotificationManager::class.java)
  manager.createNotificationChannel(NotificationChannel("recording","Recording",NotificationManager.IMPORTANCE_LOW))
  val launch=PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE)
  val stop=PendingIntent.getService(this,1,Intent(this,RecordingService::class.java).setAction(STOP),PendingIntent.FLAG_IMMUTABLE)
  val note=Notification.Builder(this,"recording").setSmallIcon(android.R.drawable.ic_btn_speak_now).setContentTitle("Meetily Ultra recording").setContentText(if(playback)intent?.getStringExtra("capture_label")?:"All permitted app audio" else "Microphone recording").setContentIntent(launch).setOngoing(true).addAction(Notification.Action.Builder(null,"Stop",stop).build()).build()
  try {
   startForeground(1,note,if(playback)ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION else if(Build.VERSION.SDK_INT>=30)ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0)
   if(playback){
    @Suppress("DEPRECATION") val data=intent!!.getParcelableExtra<Intent>("projection")?:error("Capture permission missing")
    projection=getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK,data)
    projection!!.registerCallback(object:MediaProjection.Callback(){override fun onStop(){stopping.set(true)}},Handler(mainLooper))
   }
   wake=(getSystemService(POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"Meetily:recording").apply{acquire(4*60*60*1000L)}
   thread=Thread({
    try{record(intent!!,playback)}
    catch(t:Throwable){
     capture?.release();capture=null
     projection?.stop()
     wake?.let{if(it.isHeld)it.release()}
     current.value=RecordingState(message="Recording interrupted: "+(t.message?:"Check free storage"))
     stopForeground(STOP_FOREGROUND_REMOVE);stopSelf()
    }
   },"meetily-capture").also{it.start()}
  }catch(t:Throwable){current.value=RecordingState(message=t.message?:"Cannot start recording");stopSelf()}
  return START_NOT_STICKY
 }
 private fun record(intent:Intent,playback:Boolean) {
  val store=Store(this);val folder=store.create();val data=store.read(folder)
  var engine:SpeechEngine?=null
  val engineId=intent.getStringExtra("engine")?:"tinyasr"
  var ownsEngine=false
  // Only the ASR executor owns the engine and transcript. Audio writes happen on capture.
  val asr=ThreadPoolExecutor(1,1,0L,TimeUnit.MILLISECONDS,ArrayBlockingQueue<Runnable>(32))
  val words=JSONArray();val finalText=StringBuilder()
  var samples=0L
  val liveAccepting=AtomicBoolean(true)
  fun events(raw:String){
   val list=JSONArray(raw)
   for(i in 0 until list.length()){
    val event=list.getJSONObject(i)
    when(event.optString("type")){
     "commit"->{
      val w=event.optJSONArray("words")?:continue
      if(w.length()==0)continue
      val body=(0 until w.length()).joinToString(" "){w.getJSONObject(it).optString("text")}.trim()
      if(body.isEmpty())continue
      val row=JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("transcript",body).put("speaker",if(playback)"Device audio" else "Microphone").put("audio_start_time",w.getJSONObject(0).optDouble("start",0.0)).put("audio_end_time",w.getJSONObject(w.length()-1).optDouble("end",0.0)).put("words",w)
      words.put(row);finalText.append(body).append("\n")
      synchronized(data){data.put("transcripts",words);store.write(folder,data)}
      current.value=current.value.copy(text=finalText.toString(),partial="")
     }
     "partial"->{
      val open=event.optJSONArray("open")?:JSONArray()
      val tail=event.optJSONArray("tail")?:JSONArray()
      val body=JSONArray().also{a->for(j in 0 until open.length())a.put(open.get(j));for(j in 0 until tail.length())a.put(tail.get(j))}
      current.value=current.value.copy(partial=(0 until body.length()).joinToString(" "){body.getJSONObject(it).optString("text")})
     }
    }
   }
  }
  current.value=RecordingState(folder.name,true,message="Recording")
  try {
   synchronized(data){data.put("source",if(playback)"Device audio" else "Microphone").put("engine",engineId).put("transcription_complete",false);store.write(folder,data)}
   if(intent.getBooleanExtra("transcribe",false)){
    asr.execute{
     try {
      check(NativeJobs.slot.tryAcquire()){"Another local transcription is running"}
      ownsEngine=true
      engine=SpeechEngine.open(this,engineId,intent.getStringExtra("language")?:"en")
      if(engineId!="tinyasr")current.value=current.value.copy(message="Recording · $engineId · captions after speech pauses (up to 12 s)")
     }catch(t:Throwable){if(ownsEngine){NativeJobs.slot.release();ownsEngine=false};liveAccepting.set(false);current.value=current.value.copy(message="Transcription unavailable: "+(t.message?:"model failed"))}
    }
   }
   val format=AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(16000).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()
   val builder=AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(maxOf(32000,AudioRecord.getMinBufferSize(16000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT)))
   if(playback){
    val requested=intent.getStringExtra("capture_package")
    val resolved=requested?.let{packageManager.getApplicationInfo(it,0).uid}
    val uid=CaptureScope.matchingUid(requested,resolved,intent.getIntExtra("capture_uid",-1).takeIf{it>=0})
    val policy=AudioPlaybackCaptureConfiguration.Builder(projection!!)
     .addMatchingUsage(AudioAttributes.USAGE_MEDIA).addMatchingUsage(AudioAttributes.USAGE_GAME).addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
    if(uid!=null)policy.addMatchingUid(uid) else policy.excludeUid(android.os.Process.myUid())
    builder.setAudioPlaybackCaptureConfig(policy.build())
    synchronized(data){data.put("capture_package",requested).put("capture_uid",uid).put("capture_label",intent.getStringExtra("capture_label")?:"All permitted audio");store.write(folder,data)}
   }else builder.setAudioSource(MediaRecorder.AudioSource.MIC)
   check(checkSelfPermission(Manifest.permission.RECORD_AUDIO)==PackageManager.PERMISSION_GRANTED){"Microphone permission was revoked"}
   capture=builder.build()
   check(capture!!.state==AudioRecord.STATE_INITIALIZED){"Audio input unavailable"}
   capture!!.registerAudioRecordingCallback(Executors.newSingleThreadExecutor{r->Thread(r,"route-events").apply{isDaemon=true}},object:AudioManager.AudioRecordingCallback(){
    override fun onRecordingConfigChanged(configs:MutableList<AudioRecordingConfiguration>){
     if(configs.any{it.isClientSilenced})current.value=current.value.copy(message="Android silenced this recording. Check the other app.")
    }
   })
   val audio=File(folder,"audio.wav");Wav.header(audio,0)
   RandomAccessFile(audio,"rw").use{file->
    file.seek(44);capture!!.startRecording()
    val pcm=ShortArray(3200)
    var savedAt=0L
    while(!stopping.get()){
     val n=capture!!.read(pcm,0,pcm.size)
     check(n>0){"Audio capture stopped ($n)"}
     val bytes=ByteArray(n*2)
     for(i in 0 until n){bytes[i*2]=(pcm[i].toInt() and 255).toByte();bytes[i*2+1]=(pcm[i].toInt() shr 8).toByte()}
     file.write(bytes);samples+=n
     synchronized(data){
      val annotations=data.optJSONArray("annotations")?:JSONArray()
      while(true){
       val at=markers.poll()?:break
       annotations.put(JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("kind","bookmark").put("audioTime",at).put("label","Bookmark"))
      }
      data.put("annotations",annotations)
     }
     current.value=current.value.copy(seconds=samples/16000.0,level=(pcm.take(n).maxOfOrNull{kotlin.math.abs(it.toInt())}?:0)/32768f)
     if(samples-savedAt>=32000){file.fd.sync();synchronized(data){data.put("samples",samples);store.write(folder,data)};savedAt=samples}
     if(intent.getBooleanExtra("transcribe",false)&&liveAccepting.get()){
      val floats=FloatArray(n){pcm[it]/32768f}
      try{asr.execute{if(engine!=null&&liveAccepting.get())try{events(engine!!.push(floats))}catch(t:Throwable){liveAccepting.set(false);current.value=current.value.copy(message="Transcription failed. Audio is saved: "+(t.message?:"engine error"))}}}
      catch(_:RejectedExecutionException){liveAccepting.set(false);current.value=current.value.copy(message="Live transcript paused because inference fell behind. Run Transcribe saved audio after stopping.")}
     }
    }
    file.fd.sync()
   }
   synchronized(data){
    val marks=data.optJSONArray("annotations")?:JSONArray()
    while(true){val at=markers.poll()?:break;marks.put(JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("kind","bookmark").put("audioTime",at).put("label","Bookmark"))}
    data.put("annotations",marks)
   }
   Wav.header(audio,samples*2)
   synchronized(data){data.put("samples",samples).put("state","finishing");store.write(folder,data)}
  }catch(t:Throwable){
   synchronized(data){data.put("samples",samples).put("state","interrupted").put("error",t.message);store.write(folder,data)}
   current.value=current.value.copy(message=t.message?:"Recording interrupted")
   File(folder,"audio.wav").takeIf{it.length()>=44}?.let{Wav.header(it,it.length()-44)}
  }finally{
   capture?.run{try{stop()}catch(_:Throwable){};release()};capture=null
   projection?.stop()
   current.value=current.value.copy(message="Finishing transcription")
   // Drain accepted work, flush the final sentence and only then publish completion.
   asr.shutdown()
   asr.awaitTermination(90,TimeUnit.SECONDS)
   if(!asr.isTerminated){
    // Do not free the native session while it is still executing. Keep the
    // service alive until its owner returns, preserving both memory and audio.
    current.value=current.value.copy(message="Waiting for transcription to finish")
    while(!asr.awaitTermination(5,TimeUnit.SECONDS)){}
   }
   run{
    if(engine!=null){
     try{events(engine!!.finish())}catch(_:Throwable){liveAccepting.set(false)}
     finally{try{engine!!.close()}catch(_:Throwable){liveAccepting.set(false)}}
    }
    synchronized(data){data.put("transcription_complete",engine!=null&&liveAccepting.get());store.write(folder,data)}
    if(ownsEngine){NativeJobs.slot.release();ownsEngine=false}
    synchronized(data){if(data.optString("state")!="interrupted")data.put("state","saved");store.write(folder,data)}
    current.value=current.value.copy(running=false,message="Saved on this phone")
   }
   wake?.let{if(it.isHeld)it.release()}
   stopForeground(STOP_FOREGROUND_REMOVE);stopSelf()
  }
 }
 override fun onDestroy(){stopping.set(true);super.onDestroy()}
}
