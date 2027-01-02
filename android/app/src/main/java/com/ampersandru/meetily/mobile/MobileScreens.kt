package com.ampersandru.meetily.mobile

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

@Composable fun LiveTranscript(state:RecordingState,modifier:Modifier=Modifier,onSpeaker:(String)->Unit={}){
 val list=rememberLazyListState()
 var follow by remember{mutableStateOf(true)}
 LaunchedEffect(state.rows.size,state.partial,state.rows.lastOrNull()?.speaker,follow){
  if(follow)list.scrollToItem(state.rows.size)
 }
 Column(modifier){
  Row{Text("Live transcript",Modifier.weight(1f),style=MaterialTheme.typography.titleMedium)
   TextButton(onClick={follow=!follow}){Text(if(follow)"Following ↓" else "Follow latest ↓")}
  }
  LazyColumn(state=list,modifier=Modifier.weight(1f).fillMaxWidth(),verticalArrangement=Arrangement.spacedBy(8.dp)){
   items(state.rows,key={it.id}){row->Card(Modifier.fillMaxWidth()){
    Column(Modifier.padding(12.dp)){Text(row.speaker+" · "+mobileTime(row.start),modifier=Modifier.clickable{onSpeaker(row.speaker)},color=MaterialTheme.colorScheme.primary);Text(row.text)}
   }}
   item{Text(state.partial.ifBlank{if(state.rows.isEmpty())"Speech will appear here…" else ""},color=MaterialTheme.colorScheme.primary)}
  }
 }
}
fun mobileTime(time:Double):String{val s=time.toLong().coerceAtLeast(0);return "%d:%02d".format(s/60,s%60)}
@Composable fun MeetingPhoto(file:File,time:Double){
 var bitmap by remember(file.path){mutableStateOf<android.graphics.Bitmap?>(null)}
 LaunchedEffect(file.path){bitmap=withContext(Dispatchers.IO){android.graphics.BitmapFactory.decodeFile(file.path,android.graphics.BitmapFactory.Options().apply{inSampleSize=4})}}
 Column{Text("Photo · "+mobileTime(time));bitmap?.let{Image(it.asImageBitmap(),"Meeting photo at "+mobileTime(time),Modifier.fillMaxWidth().heightIn(max=280.dp))}}
}
