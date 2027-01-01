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
import kotlinx.coroutines.flow.update
import android.os.Process
import org.json.*
import java.io.*
import java.util.concurrent.*
import java.util.concurrent.atomic.AtomicBoolean

data class LiveRow(val id:String,val text:String,val speaker:String,val start:Double)

data class RecordingState(val id:String="",val running:Boolean=false,val partial:String="",val seconds:Double=0.0,val message:String="Ready",val level:Float=0f,val rows:List<LiveRow> = emptyList(),val speakerStatus:String="")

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
  var diarizer:NemotronNative?=null;var diarizerHandle=0L;var diarizedSamples=0L;var diarizationComplete=false
  var speakerTurns=emptyList<SpeakerTurn>();var lastTurnsJson=""
  val wantsSpeakers=intent.getBooleanExtra("diarize",false)
  fun publishRows(rows:JSONArray){
   current.update{it.copy(rows=(0 until rows.length()).map{val row=rows.getJSONObject(it);LiveRow(row.optString("id"),row.optString("transcript"),row.optString("speaker"),row.optDouble("audio_start_time"))})}
  }
  fun applySpeakers(raw:String){
   if(raw==lastTurnsJson)return
   lastTurnsJson=raw
   val turns=JSONArray(raw)
   speakerTurns=(0 until turns.length()).map{val t=turns.getJSONObject(it);SpeakerTurn(t.getDouble("start"),t.getDouble("end"),t.getInt("speaker"))}
   synchronized(data){
    val rows=data.optJSONArray("transcripts")?:JSONArray()
    for(i in 0 until rows.length()){val row=rows.getJSONObject(i);row.put("speaker",TurnAttribution.label(row.optDouble("audio_start_time"),row.optDouble("audio_end_time"),row.optString("speaker"),speakerTurns))}
    data.put("speaker_turns",JSONArray().also{out->speakerTurns.forEach{out.put(JSONObject().put("start",it.start).put("end",it.end).put("speaker","Speaker "+it.speaker))}})
    store.write(folder,data);publishRows(rows)
   }
  }
  val engineId=intent.getStringExtra("engine")?:"tinyasr"
  var ownsEngine=false
  // Inference sessions and transcript mutations belong to this executor. Stop
  // transfers ownership only after drain/join; capture never runs native inference.
  val asr=ThreadPoolExecutor(1,1,0L,TimeUnit.MILLISECONDS,ArrayBlockingQueue<Runnable>(32))
  val words=JSONArray()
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
      row.put("source",if(playback)"Device audio" else "Microphone")
      row.put("speaker",TurnAttribution.label(row.optDouble("audio_start_time"),row.optDouble("audio_end_time"),row.getString("speaker"),speakerTurns))
      synchronized(data){words.put(row);data.put("transcripts",words);store.write(folder,data)}
      publishRows(words)
      current.update{it.copy(partial="")}
     }
     "partial"->{
      val open=event.optJSONArray("open")?:JSONArray()
      val tail=event.optJSONArray("tail")?:JSONArray()
      val body=JSONArray().also{a->for(j in 0 until open.length())a.put(open.get(j));for(j in 0 until tail.length())a.put(tail.get(j))}
      current.update{it.copy(partial=(0 until body.length()).joinToString(" "){body.getJSONObject(it).optString("text")})}
     }
    }
   }
  }
  current.value=RecordingState(folder.name,true,message="Recording")
  try {
   synchronized(data){data.put("source",if(playback)"Device audio" else "Microphone").put("engine",engineId).put("transcription_complete",false);store.write(folder,data)}
   if(intent.getBooleanExtra("transcribe",false)||wantsSpeakers){
    asr.execute{
     try {
      check(NativeJobs.slot.tryAcquire()){"Another local model is running"}
      ownsEngine=true
      if(intent.getBooleanExtra("transcribe",false))try{
       engine=SpeechEngine.open(this,engineId,intent.getStringExtra("language")?:"en")
      }catch(t:Throwable){current.update{it.copy(message="Transcription unavailable: "+t.message)}}
      if(wantsSpeakers)try{
       check(EngineModels.ready(this,"nemotron")){"Download Nemotron first"}
       diarizer=NemotronNative();diarizerHandle=diarizer!!.open(File(filesDir,"models/nemotron/model.gguf").path,true)
       current.update{it.copy(speakerStatus="Live Nemotron · CPU · labels may revise")}
      }catch(t:Throwable){current.update{it.copy(speakerStatus="Speaker matching unavailable: "+t.message)}}
      if(engine==null&&diarizerHandle==0L)liveAccepting.set(false)
     }catch(t:Throwable){liveAccepting.set(false);current.update{it.copy(message=t.message?:"Model unavailable")}}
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
     if(configs.any{it.isClientSilenced})current.update{it.copy(message="Android silenced this recording. Check the other app.")}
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
     current.update{it.copy(seconds=samples/16000.0,level=(pcm.take(n).maxOfOrNull{kotlin.math.abs(it.toInt())}?:0)/32768f)}
     if(samples-savedAt>=32000){file.fd.sync();synchronized(data){data.put("samples",samples);store.write(folder,data)};savedAt=samples}
     if((intent.getBooleanExtra("transcribe",false)||wantsSpeakers)&&liveAccepting.get()){
      val floats=FloatArray(n){pcm[it]/32768f}
      try{asr.execute{if(liveAccepting.get()){
       if(engine!=null)try{events(engine!!.push(floats))}catch(t:Throwable){try{engine?.close()}finally{engine=null};current.update{it.copy(message="Transcription failed. Audio is saved: "+t.message)}}
       if(diarizerHandle!=0L)try{
        diarizer!!.feed(diarizerHandle,floats);diarizedSamples+=floats.size
        if(diarizedSamples>=32000){applySpeakers(diarizer!!.snapshot(diarizerHandle));diarizedSamples=0}
       }catch(t:Throwable){try{diarizer?.close(diarizerHandle)}finally{diarizerHandle=0};current.update{it.copy(speakerStatus="Live speakers stopped: "+t.message)}}
      }}}
      catch(_:RejectedExecutionException){liveAccepting.set(false);current.update{it.copy(message="Live processing fell behind. Audio is saved; run saved-audio processing after stopping.",speakerStatus="Live speakers paused")}}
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
   current.update{it.copy(message=t.message?:"Recording interrupted")}
   File(folder,"audio.wav").takeIf{it.length()>=44}?.let{Wav.header(it,it.length()-44)}
  }finally{
   capture?.run{try{stop()}catch(_:Throwable){};release()};capture=null
   projection?.stop()
   current.update{it.copy(message="Finishing transcription")}
   // Drain accepted work, flush the final sentence and only then publish completion.
   asr.shutdown()
   asr.awaitTermination(90,TimeUnit.SECONDS)
   if(!asr.isTerminated){
    // Do not free the native session while it is still executing. Keep the
    // service alive until its owner returns, preserving both memory and audio.
    current.update{it.copy(message="Waiting for transcription to finish")}
    while(!asr.awaitTermination(5,TimeUnit.SECONDS)){}
   }
   try{
    if(engine!=null){
     try{events(engine!!.finish())}catch(_:Throwable){liveAccepting.set(false)}
     finally{try{engine!!.close()}catch(_:Throwable){liveAccepting.set(false)}}
    }
    if(diarizerHandle!=0L){
     try{applySpeakers(diarizer!!.finish(diarizerHandle));diarizationComplete=liveAccepting.get()}catch(t:Throwable){current.update{it.copy(speakerStatus="Speaker flush failed: "+t.message)}}
     finally{try{diarizer?.close(diarizerHandle)}finally{diarizerHandle=0}}
    }
    synchronized(data){data.put("transcription_complete",engine!=null&&liveAccepting.get()).put("live_diarization",wantsSpeakers).put("diarization_complete",diarizationComplete);store.write(folder,data)}
    if(ownsEngine){NativeJobs.slot.release();ownsEngine=false}
    synchronized(data){if(data.optString("state")!="interrupted")data.put("state","saved");store.write(folder,data)}
    current.update{it.copy(running=false,message="Saved on this phone")}
   }finally{
    if(ownsEngine){NativeJobs.slot.release();ownsEngine=false}
    wake?.let{if(it.isHeld)it.release()}
    stopForeground(STOP_FOREGROUND_REMOVE);stopSelf()
   }
  }
 }
 override fun onDestroy(){stopping.set(true);super.onDestroy()}
}
