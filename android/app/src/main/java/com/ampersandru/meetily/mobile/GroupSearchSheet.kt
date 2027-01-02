package com.ampersandru.meetily.mobile
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*
import org.json.*
@OptIn(ExperimentalMaterial3Api::class)
@Composable fun GroupSearchSheet(session:Session?,group:String,title:String,query:String,mode:String,local:suspend ()->List<JSONObject>,dismiss:()->Unit,open:(JSONObject)->Unit,meeting:String?=null){
 var rows by remember(session,group,query,mode,meeting){mutableStateOf<List<JSONObject>>(emptyList())}
 var loading by remember{mutableStateOf(true)}
 var error by remember{mutableStateOf("")}
 LaunchedEffect(session,group,query,mode,meeting){
  loading=true;error=""
  try{
   rows=if(session!=null){
    val raw=Api(session).rawCancellable("api/v1/search",SearchEvidence.request(query,mode,group.takeIf{it.isNotBlank()},meeting=meeting))
    withContext(Dispatchers.Default){val result=JSONArray(raw);(0 until result.length()).map{result.getJSONObject(it)}}
   }else withContext(Dispatchers.IO){SearchEvidence.local(local(),query)}
  }catch(t:CancellationException){throw t}catch(t:Throwable){error=t.message?:"Search failed"}finally{loading=false}
 }
 ModalBottomSheet(onDismissRequest=dismiss,sheetState=rememberModalBottomSheetState(skipPartiallyExpanded=true)){
  Column(Modifier.fillMaxWidth().fillMaxHeight(0.85f).padding(16.dp),verticalArrangement=Arrangement.spacedBy(12.dp)){
   Row{Text("Search · "+title,Modifier.weight(1f),style=MaterialTheme.typography.titleLarge);TextButton(onClick=dismiss){Text(if(loading)"Stop"else "Close")}}
   Text(query,style=MaterialTheme.typography.titleMedium)
   if(loading)LinearProgressIndicator(Modifier.fillMaxWidth())
   if(error.isNotBlank())Text(error,color=MaterialTheme.colorScheme.error)
   LazyColumn(Modifier.weight(1f),verticalArrangement=Arrangement.spacedBy(8.dp)){
    if(!loading&&rows.isEmpty()&&error.isBlank())item{Text("No results in this scope")}
    items(rows){row->Card(Modifier.fillMaxWidth().clickable{open(row)}){
     Column(Modifier.padding(12.dp),verticalArrangement=Arrangement.spacedBy(8.dp)){
      Text(row.optString("filename").takeIf{it.isNotBlank()&&it!="null"}?:ServerRows.title(row),style=MaterialTheme.typography.titleMedium)
      if(session!=null)SearchPreview(row,session)
      Text(row.optString("snippet",row.optString("created_at",row.optString("created"))),style=MaterialTheme.typography.bodyMedium)
      row.optDouble("audioStartTime",Double.NaN).takeIf{it.isFinite()}?.let{Text(mobileTime(it),style=MaterialTheme.typography.labelSmall)}
     }
    }}
   }
  }
 }
}
