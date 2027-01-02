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
import java.util.concurrent.atomic.AtomicLong

data class LiveRow(val id:String,val text:String,val speaker:String,val start:Double)

data class RecordingState(val id:String="",val running:Boolean=false,val partial:String="",val seconds:Double=0.0,val message:String="Ready",val level:Float=0f,val rows:List<LiveRow> = emptyList(),val speakerStatus:String="",val voiceStatus:String="",val finishing:Boolean=false,val captureStatus:String="",val appAudio:Boolean=false,val micEnabled:Boolean=false,val paused:Boolean=false)

class RecordingService:Service() {
 companion object {
  val current=MutableStateFlow(RecordingState())
  const val STOP="stop"
  const val PAUSE="pause"
  const val BOOKMARK="bookmark"
  const val ASSIGN_SPEAKER="assign-speaker"
  const val SET_MIC="set-microphone"
 }
 private val stopping=AtomicBoolean(false)
 private val paused=AtomicBoolean(false)
 private var captureLabel="Recording"
 private val micRequested=AtomicBoolean(false)
 private var thread:Thread?=null
 private val markers=ConcurrentLinkedQueue<Double>()
 private val assignments=ConcurrentLinkedQueue<Triple<String,String,String?>>()
 private var projection:MediaProjection?=null
 private var capture:AudioRecord?=null
 private var microphone:AudioRecord?=null
 private var routeEvents:ExecutorService?=null
 private var wake:PowerManager.WakeLock?=null
 private fun notification(finishing:Boolean=current.value.finishing):Notification{
  val launch=PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE)
  val stop=PendingIntent.getService(this,1,Intent(this,RecordingService::class.java).setAction(STOP),PendingIntent.FLAG_IMMUTABLE)
  val pause=PendingIntent.getService(this,2,Intent(this,RecordingService::class.java).setAction(PAUSE),PendingIntent.FLAG_IMMUTABLE)
  return Notification.Builder(this,"recording").setSmallIcon(android.R.drawable.ic_btn_speak_now)
   .setContentTitle(if(finishing)"Meetily Ultra · finishing"else if(paused.get())"Meetily Ultra · paused"else "Meetily Ultra recording").setContentText(captureLabel)
   .setContentIntent(launch).setOngoing(true).setAutoCancel(false).setOnlyAlertOnce(true)
   .apply{if(!finishing)addAction(Notification.Action.Builder(null,if(paused.get())"Resume"else "Pause",pause).build())}
   .addAction(Notification.Action.Builder(null,"Stop",stop).build()).build().apply{flags=flags or Notification.FLAG_NO_CLEAR}
 }
 override fun onBind(intent:Intent?)=null
 override fun onStartCommand(intent:Intent?,flags:Int,startId:Int):Int {
  if(intent?.action in listOf(PAUSE,STOP,SET_MIC,BOOKMARK,ASSIGN_SPEAKER)&&thread==null&&!current.value.running){stopSelf();return START_NOT_STICKY}
  if(intent?.action==PAUSE){
   if(current.value.running&&!current.value.finishing){
    paused.set(!paused.get())
    current.update{it.copy(paused=paused.get(),level=0f)}
    getSystemService(NotificationManager::class.java).notify(1,notification())
   }
   return START_NOT_STICKY
  }
  if(intent?.action==SET_MIC){
   if(current.value.running&&current.value.appAudio&&!current.value.finishing)micRequested.set(intent.getBooleanExtra("enabled",false))
   return START_NOT_STICKY
  }
  if(intent?.action==ASSIGN_SPEAKER){assignments.add(Triple(intent.getStringExtra("speaker")?:"",intent.getStringExtra("name")?:"",intent.getStringExtra("person_id")));return START_NOT_STICKY}
  if(intent?.action==BOOKMARK){markers.add(current.value.seconds);return START_NOT_STICKY}
  if(intent?.action==STOP){stopping.set(true);current.update{it.copy(finishing=true,message="Finishing this meeting")};getSystemService(NotificationManager::class.java).notify(1,notification());return START_NOT_STICKY}
  if(thread!=null)return START_NOT_STICKY
  val playback=intent?.getBooleanExtra("playback",false)==true
  val includeMic=playback&&intent?.getBooleanExtra("include_mic",false)==true
  micRequested.set(includeMic)
  val manager=getSystemService(NotificationManager::class.java)
  manager.createNotificationChannel(NotificationChannel("recording","Recording",NotificationManager.IMPORTANCE_LOW))
  captureLabel=if(playback)intent?.getStringExtra("capture_label")?:"All permitted app audio"else "Microphone recording"
  val note=notification(finishing=false)
  try {
   startForeground(1,note,if(playback)ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION or (if(Build.VERSION.SDK_INT>=30)ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0) else if(Build.VERSION.SDK_INT>=30)ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0)
   if(playback){
    @Suppress("DEPRECATION") val data=intent!!.getParcelableExtra<Intent>("projection")?:error("Capture permission missing")
    projection=getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK,data)
    projection!!.registerCallback(object:MediaProjection.Callback(){override fun onStop(){stopping.set(true)}},Handler(mainLooper))
   }
   wake=(getSystemService(POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"Meetily:recording").apply{acquire(4*60*60*1000L)}
   thread=Thread({
    try{record(intent!!,playback)}
    catch(t:Throwable){
     capture?.release();capture=null;microphone?.release();microphone=null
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
  var usedMic=false
  val sourceTimeline=SourceTimeline()
  var systemFile:RandomAccessFile?=null;var micFile:RandomAccessFile?=null
  var engine:SpeechEngine?=null
  var diarizer:NemotronNative?=null;var diarizerHandle=0L;var diarizedSamples=0L;var diarizationComplete=false
  val speakerTurns=java.util.concurrent.atomic.AtomicReference(emptyList<SpeakerTurn>());var lastTurnsJson="";var processingError:String?=null
  val manualNames=ConcurrentHashMap<String,Pair<String,String?>>()
  val voiceLabels=VoiceLabels()
  val matchingSession=if(intent.getBooleanExtra("server_voice_matching",false))Vault(this).load()else null
  fun newMatcher()=matchingSession?.let{session->LiveVoiceMatcher(this,session){status->current.update{it.copy(voiceStatus=status)}}}
  val serverMatcher=java.util.concurrent.atomic.AtomicReference(newMatcher())
  var nextMatchCheck=0L
  val wantsSpeakers=intent.getBooleanExtra("diarize",false)
  val fastSpeakers=intent.getBooleanExtra("fast_speakers",false)
  fun publishRows(rows:JSONArray){
   current.update{it.copy(rows=(0 until rows.length()).map{val row=rows.getJSONObject(it);LiveRow(row.optString("id"),row.optString("transcript"),row.optString("speaker"),row.optDouble("audio_start_time"))})}
  }
  fun applySpeakers(raw:String){
   if(raw==lastTurnsJson)return
   lastTurnsJson=raw
   val turns=JSONArray(raw)
   speakerTurns.set((0 until turns.length()).map{val t=turns.getJSONObject(it);SpeakerTurn(t.getDouble("start"),t.getDouble("end"),t.getInt("speaker"))})
   synchronized(data){
    val rows=data.optJSONArray("transcripts")?:JSONArray()
    for(i in 0 until rows.length()){
     val row=rows.getJSONObject(i);if(row.optString("speaker_assignment").startsWith("manual"))continue
     val previous=row.optString("diarization_speaker",row.optString("speaker"))
     val label=TurnAttribution.label(row.optDouble("audio_start_time"),row.optDouble("audio_end_time"),previous,speakerTurns.get())
     row.put("speaker",label).put("diarization_speaker",label)
     if(row.optString("speaker_assignment")=="server_voice_match_unconfirmed"){row.remove("person_id");row.remove("speaker_assignment")}
     manualNames[label]?.let{(name,id)->row.put("speaker",name).put("speaker_assignment","manual");if(id!=null)row.put("person_id",id)}
    }
    voiceLabels.reconcile(speakerTurns.get());voiceLabels.apply(rows)
    data.put("speaker_turns",JSONArray().also{out->speakerTurns.get().forEach{out.put(JSONObject().put("start",it.start).put("end",it.end).put("speaker","Speaker "+it.speaker))}})
    store.write(folder,data);publishRows(rows)
   }
  }
  val engineId=intent.getStringExtra("engine")?:"tinyasr"
  var ownsEngine=false
  // Inference sessions and transcript mutations belong to this executor. Stop
  // transfers ownership only after drain/join; capture never runs native inference.
  val asr=Executors.newSingleThreadExecutor()
  val speakers=Executors.newSingleThreadExecutor()
  val available=AtomicLong(0)
  val captureDone=AtomicBoolean(false)
  val spool=File(folder,"audio.wav")
  val wantsTranscript=intent.getBooleanExtra("transcribe",false)
  var consumed=0L
  val words=JSONArray()
  var samples=0L;var micGapSamples=0L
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
      row.put("source",if(playback)sourceTimeline.source(row.optDouble("audio_start_time"),row.optDouble("audio_end_time"))else if(playback)"Device audio" else "Microphone")
      row.put("speaker",TurnAttribution.label(row.optDouble("audio_start_time"),row.optDouble("audio_end_time"),row.getString("speaker"),speakerTurns.get()))
      manualNames[row.optString("speaker")]?.let{(name,id)->row.put("speaker",name).put("speaker_assignment","manual");if(id!=null)row.put("person_id",id)}
      synchronized(data){words.put(row);data.put("transcripts",words);voiceLabels.apply(words);store.write(folder,data)}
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
  current.value=RecordingState(folder.name,true,message="Recording",appAudio=playback,micEnabled=!playback,voiceStatus=if(matchingSession!=null)"Server voice profiles · waiting for clear speech" else if(intent.getBooleanExtra("server_voice_matching",false))"Sign in for server voice matching" else "")
  try {
   synchronized(data){data.put("source",if(playback)"Device audio" else "Microphone").put("engine",if(intent.getStringExtra("transcription_target")=="server")"server" else engineId).put("transcription_target",intent.getStringExtra("transcription_target")?:"phone").put("transcription_complete",false).put("post_target",intent.getStringExtra("post_target")?:"phone").put("summary_target",intent.getStringExtra("summary_target")?:"server").put("post_engine",intent.getStringExtra("post_engine")?:"tinyasr").put("language",intent.getStringExtra("language")?:"en");store.write(folder,data)}
   if(wantsTranscript||wantsSpeakers){
    asr.execute{
     try {
      check(NativeJobs.slot.tryAcquire()){"Another local model is running"}
      ownsEngine=true
      if(wantsTranscript)try{
       engine=if(intent.getStringExtra("transcription_target")=="server")RemoteSpeech(Vault(this).load()?:error("Sign in for server transcription"))else SpeechEngine.open(this,engineId,intent.getStringExtra("language")?:"en")
      }catch(t:Throwable){processingError="Transcription unavailable: "+t.message;current.update{it.copy(message=processingError!!)}}
      if(wantsSpeakers)speakers.execute{
       var cursor=0L;var fast=fastSpeakers;var matchingPaused=false
       android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND)
       try{
        check(EngineModels.ready(this,"nemotron")){"Download Nemotron first"}
        diarizer=NemotronNative();diarizerHandle=diarizer!!.open(File(filesDir,"models/nemotron/model.gguf").path,true,fast)
        current.update{it.copy(speakerStatus=if(fast)"Live Nemotron · fast labels · CPU" else "Live Nemotron · buffered labels (~30 s) · CPU")}
        while(!captureDone.get()||cursor<available.get()){
         if(available.get()<=cursor){Thread.sleep(30);continue}
         val pcm=WavTail.read(spool,cursor,available.get())
         diarizer!!.feed(diarizerHandle,pcm);cursor+=pcm.size;diarizedSamples+=pcm.size
         if(diarizedSamples>=48000){
          applySpeakers(diarizer!!.snapshot(diarizerHandle));diarizedSamples=0
          if(matchingPaused&&speakerTurns.get().isNotEmpty())synchronized(data){serverMatcher.set(newMatcher());matchingPaused=false}
          val lag=(available.get()-cursor)/16000.0
          if(DiarizationPolicy.useBuffered(fast,lag)){
           diarizer!!.close(diarizerHandle);diarizerHandle=0
           // Replay saved audio to preserve absolute time. ASR has its own cursor
           // and continues while the cheaper buffered session catches up.
           diarizerHandle=diarizer!!.open(File(filesDir,"models/nemotron/model.gguf").path,true,false)
           fast=false;cursor=0;lastTurnsJson=""
           synchronized(data){voiceLabels.clear();manualNames.clear();serverMatcher.getAndSet(null)?.close();matchingPaused=true;data.put("nemotron_auto_buffered",true)}
           current.update{it.copy(speakerStatus="Switched to buffered Nemotron · transcription continues",voiceStatus="Server profile matching waits for buffered speaker ranges")}
          }else current.update{it.copy(speakerStatus=(if(fast)"Fast" else "Buffered")+" Nemotron · "+mobileTime(lag)+" behind")}
         }
        }
        applySpeakers(diarizer!!.finish(diarizerHandle));diarizationComplete=true
       }catch(t:Throwable){current.update{it.copy(speakerStatus="Speaker processing failed: "+t.message)}}
       finally{if(diarizerHandle!=0L)try{diarizer?.close(diarizerHandle)}finally{diarizerHandle=0}}
      }
      if(engine==null)liveAccepting.set(false)
      // One disk cursor owns continuous audio. Slow inference increases visible
      // latency, never a bounded-queue overflow or a compressed/gapped timeline.
      while(!captureDone.get()||consumed<available.get()){
       while(true){
        val command=assignments.poll()?:break
        for(key in manualNames.keys.toList())if(manualNames[key]?.first==command.first)manualNames[key]=command.second to command.third
        manualNames[command.first]=command.second to command.third
        synchronized(data){SpeakerNames.assign(data,command.first,command.second,command.third);store.write(folder,data);publishRows(data.optJSONArray("transcripts")?:JSONArray())}
       }
       val count=minOf(16000L,available.get()-consumed).toInt()
       if(count<=0){Thread.sleep(30);continue}
       val pcm=WavTail.read(spool,consumed,available.get())
       if(engine!=null)try{events(engine!!.push(pcm))}catch(t:Throwable){
        try{engine?.close()}finally{engine=null};liveAccepting.set(false);processingError="Transcription failed: "+t.message;current.update{it.copy(message=processingError!!)}
       }
       synchronized(data){
        val rows=data.optJSONArray("transcripts")?:JSONArray()
        if(serverMatcher.get()?.drain(voiceLabels)==true){voiceLabels.reconcile(speakerTurns.get());voiceLabels.apply(rows);store.write(folder,data);publishRows(rows)}
        if(consumed>=nextMatchCheck){serverMatcher.get()?.submit(rows,spool,available.get());nextMatchCheck=consumed+160000}
       }
       consumed+=pcm.size
       val lag=(available.get()-consumed)/16000.0
       current.update{it.copy(message=if(processingError!=null)processingError!!+" · audio retained" else if(lag>=2)"Processing "+mobileTime(lag)+" behind · audio recording is safe" else if(captureDone.get())"Finishing processing" else "Recording")}
      }

     }catch(t:Throwable){liveAccepting.set(false);current.update{it.copy(message=t.message?:"Model unavailable")}}
    }
   }
   val format=AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(16000).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()
   val builder=AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(maxOf(32000,AudioRecord.getMinBufferSize(16000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT)))
   if(playback){
    val requested=intent.getStringArrayListExtra("capture_packages")?.toList()?:intent.getStringExtra("capture_package")?.let{listOf(it)}?:emptyList()
    val expected=intent.getIntArrayExtra("capture_uids")?.toList()?:intent.getIntExtra("capture_uid",-1).let{if(requested.isEmpty())emptyList()else listOf(it)}
    val resolved=requested.map{runCatching{packageManager.getApplicationInfo(it,0).uid}.getOrNull()}
    val uids=CaptureScope.matchingUids(requested,resolved,expected)
    require(android.os.Process.myUid() !in uids){"Meetily cannot record its own playback"}
    val policy=AudioPlaybackCaptureConfiguration.Builder(projection!!)
     .addMatchingUsage(AudioAttributes.USAGE_MEDIA).addMatchingUsage(AudioAttributes.USAGE_GAME).addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
    if(uids.isNotEmpty())uids.forEach{policy.addMatchingUid(it)}else policy.excludeUid(android.os.Process.myUid())
    builder.setAudioPlaybackCaptureConfig(policy.build())
    synchronized(data){data.put("capture_packages",JSONArray(requested)).put("capture_uids",JSONArray(uids)).put("include_mic",false).put("source_tracks_reserved",true).put("capture_label",intent.getStringExtra("capture_label")?:"All permitted audio");store.write(folder,data)}

   }else builder.setAudioSource(MediaRecorder.AudioSource.MIC)
   check(checkSelfPermission(Manifest.permission.RECORD_AUDIO)==PackageManager.PERMISSION_GRANTED){"Microphone permission was revoked"}
   capture=builder.build()
   check(capture!!.state==AudioRecord.STATE_INITIALIZED){"Audio input unavailable"}
   routeEvents=Executors.newSingleThreadExecutor{r->Thread(r,"route-events").apply{isDaemon=true}}
   fun routeCallback(label:String)=object:AudioManager.AudioRecordingCallback(){
    override fun onRecordingConfigChanged(configs:MutableList<AudioRecordingConfiguration>){
     if(configs.any{it.isClientSilenced}&&current.value.id==folder.name)current.update{it.copy(captureStatus="Android silenced "+label+". Check the other app.")}
    }
   }
   capture!!.registerAudioRecordingCallback(routeEvents!!,routeCallback(if(playback)"app audio" else "the microphone"))
   if(playback){
    // Reserve aligned source journals so enabling a mic mid-call needs no
    // copying of earlier audio on the capture thread. Unused copies are removed
    // after a successful app-only recording; hardware stays stopped while off.
    for(name in listOf("system.wav","microphone.wav"))Wav.header(File(folder,name),0)
    systemFile=RandomAccessFile(File(folder,"system.wav"),"rw").apply{seek(44)}
    micFile=RandomAccessFile(File(folder,"microphone.wav"),"rw").apply{seek(44)}
   }
   val audio=spool;Wav.header(audio,0)
   RandomAccessFile(audio,"rw").use{file->
    file.seek(44);capture!!.startRecording()
    val pcm=ShortArray(3200);val micPcm=ShortArray(3200)
    var savedAt=0L
    var wasPaused=false
    while(!stopping.get()){
     if(playback&&micRequested.get()!=(microphone!=null)){
      if(micRequested.get()){
       try{
        // Commit the source role before the first possible captured mic sample.
        synchronized(data){data.put("include_mic",true);store.write(folder,data)}
        microphone=AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(maxOf(64000,AudioRecord.getMinBufferSize(16000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT))).setAudioSource(MediaRecorder.AudioSource.MIC).build()
        check(microphone!!.state==AudioRecord.STATE_INITIALIZED){"Microphone unavailable"}
        microphone!!.registerAudioRecordingCallback(routeEvents!!,routeCallback("the microphone"))
        microphone!!.startRecording();usedMic=true
        synchronized(data){val events=data.optJSONArray("microphone_events")?:JSONArray();events.put(JSONObject().put("time",samples/16000.0).put("enabled",true));data.put("microphone_events",events)}
        current.update{it.copy(micEnabled=true)}
       }catch(error:Throwable){
        runCatching{microphone?.release()};microphone=null;micRequested.set(false)
        synchronized(data){data.put("include_mic",usedMic);store.write(folder,data)}
        current.update{it.copy(micEnabled=false,captureStatus="Microphone unavailable: "+error.message+" · app audio continues")}
       }
      }else{
       runCatching{microphone?.stop()};microphone?.release();microphone=null
       synchronized(data){val events=data.optJSONArray("microphone_events")?:JSONArray();events.put(JSONObject().put("time",samples/16000.0).put("enabled",false));data.put("microphone_events",events)}
       current.update{it.copy(micEnabled=false)}
      }
     }
     val n=capture!!.read(pcm,0,pcm.size)
     check(n>0){"Audio capture stopped ($n)"}
     // Keep draining hardware while paused so resuming cannot append stale audio.
     // Paused wall time is excluded from every source file and transcript timestamp.
     if(paused.get()){
      microphone?.read(micPcm,0,n,AudioRecord.READ_NON_BLOCKING)
      if(!wasPaused){synchronized(data){val events=data.optJSONArray("pause_events")?:JSONArray();events.put(JSONObject().put("time",samples/16000.0).put("paused",true));data.put("pause_events",events);store.write(folder,data)};wasPaused=true}
      current.update{it.copy(level=0f)}
      continue
     }
     if(wasPaused){synchronized(data){val events=data.optJSONArray("pause_events")?:JSONArray();events.put(JSONObject().put("time",samples/16000.0).put("paused",false));data.put("pause_events",events);store.write(folder,data)};wasPaused=false}
     var micFrameCount=0
     val bytes=if(playback){
      val count=microphone?.read(micPcm,0,n,AudioRecord.READ_NON_BLOCKING)?:0
      micFrameCount=count.coerceAtLeast(0)
      check(count>=0){"Microphone capture failed ($count); separate audio is retained"}
      systemFile!!.write(SourceAudio.bytes(pcm,n))
      val aligned=ShortArray(n){i->if(i<count)micPcm[i]else 0}
      micFile!!.write(SourceAudio.bytes(aligned,n))
      sourceTimeline.add(samples/16000.0,(samples+n)/16000.0,SourceAudio.role(SourceAudio.energy(pcm,n),SourceAudio.energy(micPcm,count)))
      if(microphone!=null&&count<n){micGapSamples+=n-count;current.update{it.copy(captureStatus="Microphone missed "+(micGapSamples/16)+" ms · app audio continues")}}
      if(microphone!=null)SourceAudio.bytes(SourceAudio.mix(pcm,micPcm,n,count),n)else SourceAudio.bytes(pcm,n)
     }else SourceAudio.bytes(pcm,n)
     file.write(bytes);samples+=n
     synchronized(data){
      val annotations=data.optJSONArray("annotations")?:JSONArray()
      while(true){
       val at=markers.poll()?:break
       annotations.put(JSONObject().put("id",java.util.UUID.randomUUID().toString()).put("kind","bookmark").put("audioTime",at).put("label","Bookmark"))
      }
      data.put("annotations",annotations)
     }
     current.update{it.copy(seconds=samples/16000.0,level=maxOf(SourceAudio.peak(pcm,n),SourceAudio.peak(micPcm,micFrameCount))/32768f)}
     if(samples-savedAt>=32000){file.fd.sync();systemFile?.fd?.sync();micFile?.fd?.sync();synchronized(data){data.put("samples",samples);store.write(folder,data)};savedAt=samples}
     available.set(samples)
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
   liveAccepting.set(false)
   synchronized(data){data.put("samples",samples).put("state","interrupted").put("error",t.message);store.write(folder,data)}
   current.update{it.copy(message=t.message?:"Recording interrupted")}
   File(folder,"audio.wav").takeIf{it.length()>=44}?.let{Wav.header(it,it.length()-44)}
  }finally{
   capture?.run{try{stop()}catch(_:Throwable){};release()};capture=null
   microphone?.run{try{stop()}catch(_:Throwable){};release()};microphone=null
   routeEvents?.shutdownNow();routeEvents=null
   runCatching{
    var closeError:Throwable?=null
    for(file in listOf(systemFile,micFile))runCatching{file?.close()}.onFailure{closeError=it}
    closeError?.let{throw it}
    if(playback){
     for(name in listOf("system.wav","microphone.wav"))File(folder,name).takeIf{it.length()>=44}?.let{Wav.header(it,it.length()-44)}
     synchronized(data){data.put("include_mic",usedMic).put("source_activity",sourceTimeline.snapshot()).put("mic_gap_samples",micGapSamples);store.write(folder,data)}
     if(!usedMic&&data.optString("state")!="interrupted"){
      // These are our redundant source journals, never imported/user originals.
      for(name in listOf("system.wav","microphone.wav"))check(File(folder,name).delete()){"Could not remove unused source journal"}
     }
    }
   }.onFailure{error->
    current.update{it.copy(captureStatus="Source track finalization failed: "+error.message)}
    synchronized(data){data.put("state","interrupted");runCatching{store.write(folder,data)}}
   }
   projection?.stop()
   current.update{it.copy(message="Finishing transcription",finishing=true,micEnabled=false)}
   // Drain accepted work, flush the final sentence and only then publish completion.
   captureDone.set(true)
   asr.shutdown()
   asr.awaitTermination(90,TimeUnit.SECONDS)
   if(!asr.isTerminated){
    // Do not free the native session while it is still executing. Keep the
    // service alive until its owner returns, preserving both memory and audio.
    current.update{it.copy(message="Waiting for transcription to finish")}
    while(!asr.awaitTermination(5,TimeUnit.SECONDS)){}
   }
   speakers.shutdown()
   while(!speakers.awaitTermination(5,TimeUnit.SECONDS)){current.update{it.copy(message="Finishing speaker processing; audio is saved")}}
   serverMatcher.get()?.drain(voiceLabels);voiceLabels.reconcile(speakerTurns.get());serverMatcher.get()?.close()
   try{
    if(engine!=null){
     try{events(engine!!.finish())}catch(_:Throwable){liveAccepting.set(false)}
     finally{try{engine!!.close()}catch(_:Throwable){liveAccepting.set(false)}}
    }
    synchronized(data){voiceLabels.apply(data.optJSONArray("transcripts")?:JSONArray());publishRows(data.optJSONArray("transcripts")?:JSONArray());data.put("transcription_complete",engine!=null&&liveAccepting.get()).put("live_diarization",wantsSpeakers).put("diarization_complete",diarizationComplete).put("live_error",processingError);store.write(folder,data)}
    if(ownsEngine){NativeJobs.slot.release();ownsEngine=false}
    synchronized(data){if(data.optString("state")!="interrupted")data.put("state","saved");store.write(folder,data)}
    current.update{it.copy(running=false,message=if(data.optString("state")=="interrupted")"Recording interrupted · available audio retained" else "Saved on this phone")}
    runCatching{Transfers.afterProcessing(this,folder.name)}.onFailure{current.update{state->state.copy(message="Saved; automatic transfer could not be queued")}}
   }finally{
    if(ownsEngine){NativeJobs.slot.release();ownsEngine=false}
    wake?.let{if(it.isHeld)it.release()}
    stopForeground(STOP_FOREGROUND_REMOVE);stopSelf()
   }
  }
 }
 override fun onDestroy(){stopping.set(true);super.onDestroy()}
}
