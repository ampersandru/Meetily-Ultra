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
@Composable fun MiniPlayer(state:PlaybackState,controller:Playback){
 if(state.key.isBlank())return
 Surface(tonalElevation=3.dp){
  Column(Modifier.fillMaxWidth().padding(horizontal=12.dp,vertical=6.dp)){
   Row{Text(state.title,Modifier.weight(1f),maxLines=1,style=MaterialTheme.typography.titleSmall);IconButton(onClick={controller.close()}){Icon(Icons.Outlined.Close,"Close player")}}
   if(state.error.isNotBlank())Text(state.error)
   if(state.ready){
    Slider(value=state.position.toFloat(),onValueChange={controller.seek(it.toLong())},valueRange=0f..state.duration.coerceAtLeast(1).toFloat(),modifier=Modifier.fillMaxWidth())
    Row(horizontalArrangement=Arrangement.SpaceBetween,modifier=Modifier.fillMaxWidth()){
     Text(mobileTime(state.position/1000.0)+" / "+mobileTime(state.duration/1000.0),style=MaterialTheme.typography.labelSmall)
     IconButton(onClick={controller.skip(-10000)}){Icon(Icons.Outlined.Replay10,"Back 10 seconds")}
     IconButton(onClick={if(state.playing)controller.pause()else controller.play()}){Icon(if(state.playing)Icons.Outlined.Pause else Icons.Outlined.PlayArrow,if(state.playing)"Pause" else "Play")}
     IconButton(onClick={controller.skip(10000)}){Icon(Icons.Outlined.Forward10,"Forward 10 seconds")}
     var expanded by remember{mutableStateOf(false)}
     Box{TextButton(onClick={expanded=true}){Text(state.speed.toString()+"×")};DropdownMenu(expanded,{expanded=false}){listOf(0.75f,1f,1.25f,1.5f,2f).forEach{speed->DropdownMenuItem(text={Text(speed.toString()+"×")},onClick={controller.speed(speed);expanded=false})}}}
    }
   }else LinearProgressIndicator(Modifier.fillMaxWidth())
  }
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
