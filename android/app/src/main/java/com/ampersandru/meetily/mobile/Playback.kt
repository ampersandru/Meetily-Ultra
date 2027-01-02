package com.ampersandru.meetily.mobile
import android.content.Context
import android.media.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import java.io.File
data class PlaybackState(val key:String="",val title:String="",val ready:Boolean=false,val playing:Boolean=false,val position:Long=0,val duration:Long=0,val speed:Float=1f,val error:String="",val loading:Boolean=false,val peaks:List<Float> = emptyList())
class Playback(private val context:Context,private val scope:CoroutineScope){
 val state=MutableStateFlow(PlaybackState());private var player:MediaPlayer?=null;private var ticker:Job?=null
 private val audio=context.getSystemService(AudioManager::class.java)
 private val focus=AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()).setOnAudioFocusChangeListener{if(it<=AudioManager.AUDIOFOCUS_LOSS_TRANSIENT)pause()}.build()
 fun present(title:String,key:String,duration:Long){
  // Presentation never starts decoding/downloads, and refreshed titles do not reset playback.
  if(state.value.key==key){state.update{it.copy(title=title,duration=if(it.duration>0)it.duration else duration)};return}
  close();state.value=PlaybackState(key=key,title=title,duration=duration)
 }
 fun waveform(key:String,peaks:List<Float>){if(state.value.key==key)state.update{it.copy(peaks=Waveforms.bars(peaks))}}
 fun open(file:File,title:String,key:String,at:Long?=null){
  if(state.value.key==key&&state.value.ready){if(at!=null)seek(at);play();return}
  val previous=state.value;close();state.value=PlaybackState(key=key,title=title,loading=true,peaks=if(previous.key==key)previous.peaks else emptyList())
  player=MediaPlayer().apply{
   setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
   setDataSource(file.path)
   setOnPreparedListener{p->state.update{it.copy(ready=true,loading=false,duration=p.duration.toLong())};seek(at?:0);play()
    ticker=scope.launch{while(isActive){delay(200);runCatching{state.update{it.copy(position=p.currentPosition.toLong(),playing=p.isPlaying)}}}}
   }
   setOnCompletionListener{state.update{it.copy(playing=false,position=it.duration)}}
   setOnErrorListener{_,what,_->state.update{it.copy(error="Playback failed ("+what+")",playing=false,loading=false)};true}
   prepareAsync()
  }
 }
 fun play(){if(state.value.ready&&audio.requestAudioFocus(focus)==AudioManager.AUDIOFOCUS_REQUEST_GRANTED){player?.start();state.update{it.copy(playing=true)}}}
 fun pause(){runCatching{player?.pause()};state.update{it.copy(playing=false)}}
 fun seek(ms:Long){if(state.value.ready){val value=ms.coerceIn(0,state.value.duration);player?.seekTo(value.toInt());state.update{it.copy(position=value)}}}
 fun skip(delta:Long)=seek(state.value.position+delta)
 fun speed(value:Float){if(state.value.ready){val playing=state.value.playing;player?.playbackParams=PlaybackParams().setSpeed(value);if(!playing)player?.pause();state.update{it.copy(speed=value,playing=playing)}}}
 fun close(){ticker?.cancel();ticker=null;player?.release();player=null;audio.abandonAudioFocusRequest(focus);state.value=PlaybackState()}
}
