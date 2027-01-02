package com.ampersandru.meetily.mobile
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.background
import androidx.compose.foundation.text.ClickableText
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.dp
import org.json.JSONObject
@Composable fun MiniPlayer(state:PlaybackState,controller:Playback,start:()->Unit={}){
 if(state.key.isBlank())return
 Surface(tonalElevation=2.dp){
  Column(Modifier.fillMaxWidth().padding(horizontal=12.dp,vertical=5.dp)){
   Row(verticalAlignment=androidx.compose.ui.Alignment.CenterVertically){
    IconButton(onClick={controller.skip(-10000)},enabled=state.ready){Icon(Icons.Outlined.Replay10,"Back 10 seconds")}
    FilledIconButton(onClick={if(!state.ready)start()else if(state.playing)controller.pause()else controller.play()},enabled=!state.loading){
     Icon(if(state.playing)Icons.Outlined.Pause else Icons.Outlined.PlayArrow,if(state.playing)"Pause"else "Play")
    }
    IconButton(onClick={controller.skip(10000)},enabled=state.ready){Icon(Icons.Outlined.Forward10,"Forward 10 seconds")}
    Text(mobileTime(state.position/1000.0),style=MaterialTheme.typography.labelSmall)
    Box(Modifier.weight(1f).height(40.dp)){
     WaveformView(state.peaks,if(state.duration>0)state.position.toFloat()/state.duration else 0f)
     Slider(value=state.position.toFloat(),onValueChange={controller.seek(it.toLong())},valueRange=0f..state.duration.coerceAtLeast(1).toFloat(),enabled=state.ready,colors=SliderDefaults.colors(activeTrackColor=Color.Transparent,inactiveTrackColor=Color.Transparent,disabledActiveTrackColor=Color.Transparent,disabledInactiveTrackColor=Color.Transparent),modifier=Modifier.fillMaxSize())
    }
    Text(mobileTime(state.duration/1000.0),style=MaterialTheme.typography.labelSmall)
    var expanded by remember{mutableStateOf(false)}
    Box{TextButton(onClick={expanded=true}){Text(state.speed.toString()+"×")};DropdownMenu(expanded,{expanded=false}){listOf(0.75f,1f,1.25f,1.5f,2f).forEach{speed->DropdownMenuItem(text={Text("$speed×")},onClick={controller.speed(speed);expanded=false},enabled=state.ready)}}}
   }
   if(state.loading)LinearProgressIndicator(Modifier.fillMaxWidth())
   if(state.error.isNotBlank())Text(state.error,style=MaterialTheme.typography.labelSmall)
  }
 }
}
@Composable private fun WaveformView(peaks:List<Float>,position:Float){
 val color=MaterialTheme.colorScheme.onSurface.copy(alpha=0.3f);val active=MaterialTheme.colorScheme.primary
 androidx.compose.foundation.Canvas(Modifier.fillMaxSize().padding(horizontal=8.dp,vertical=6.dp)){
  if(peaks.isNotEmpty()){
   val step=size.width/peaks.size
   peaks.forEachIndexed{i,peak->val h=maxOf(2f,peak*size.height);drawLine(if(i.toFloat()/peaks.size<position)active else color,androidx.compose.ui.geometry.Offset((i+0.5f)*step,(size.height-h)/2),androidx.compose.ui.geometry.Offset((i+0.5f)*step,(size.height+h)/2),strokeWidth=maxOf(1f,step*0.6f))}
  }else drawLine(color,androidx.compose.ui.geometry.Offset(0f,size.height/2),androidx.compose.ui.geometry.Offset(size.width,size.height/2),1f)
 }
}
@Composable fun TimedTranscript(row:JSONObject,positionMs:Long?=null,onSeek:(Long)->Unit){
 val light=MaterialTheme.colorScheme.surface.luminance()>0.5
 val highlight=if(light)Color(0xFFDBEAFE)else Color(0xFF1E3A5F);val highlightText=if(light)Color(0xFF1D4ED8)else Color(0xFF93C5FD)
 val text=row.optString("transcript",row.optString("text"));val tokens=remember(row.toString()){TimedWords.tokens(row)}
 if(tokens.isEmpty()){
  val start=row.optDouble("audio_start_time",Double.NaN)
  val end=row.optDouble("audio_end_time",Double.NaN)
  val active=positionMs!=null&&start.isFinite()&&end.isFinite()&&positionMs>=start*1000&&positionMs<end*1000
  TextButton(enabled=start.isFinite(),onClick={onSeek((start*1000).toLong())}){Text(if(start.isFinite())"Play segment · "+mobileTime(start)else "Timing unavailable")}
  Text(text,modifier=if(active)Modifier.background(highlight)else Modifier,color=if(active)highlightText else MaterialTheme.colorScheme.onSurface,fontWeight=if(active)FontWeight.Bold else FontWeight.Normal)
  Text("Word timing unavailable for this segment",style=MaterialTheme.typography.labelSmall)
 }else ClickableText(buildAnnotatedString{
  append(text);val active=TimedWords.active(tokens,positionMs)
  if(active!=null)addStyle(SpanStyle(background=highlight,color=highlightText,fontWeight=FontWeight.Bold),active.from,active.until)
 },style=LocalTextStyle.current.copy(color=MaterialTheme.colorScheme.onSurface),onClick={offset->tokens.firstOrNull{offset in it.from until it.until}?.let{onSeek(it.startMs)}})
}
