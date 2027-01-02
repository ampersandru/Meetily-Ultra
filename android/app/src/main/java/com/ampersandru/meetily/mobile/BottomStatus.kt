package com.ampersandru.meetily.mobile
import androidx.compose.animation.*
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import kotlinx.coroutines.delay
import androidx.compose.ui.unit.dp
@Composable fun BottomStatus(message:String,activity:List<Pair<String,String>>,open:()->Unit){
 var minimized by remember{mutableStateOf(false)}
 var closed by remember{mutableStateOf("")}
 val token=message+"|"+activity.map{it.first}.sorted().joinToString(",")
 var expired by remember{mutableStateOf("")}
 LaunchedEffect(token,activity.isEmpty()){
  if(activity.isEmpty()&&message.isNotBlank()){delay(5000);expired=token}
 }
 val visible=(message.isNotBlank()||activity.isNotEmpty())&&closed!=token&&expired!=token
 AnimatedVisibility(visible,enter=fadeIn(tween(200))+slideInVertically{it/3},exit=fadeOut(tween(200))+slideOutVertically{it/3}){
  Surface(Modifier.fillMaxWidth().padding(horizontal=12.dp,vertical=6.dp).animateContentSize().clip(RoundedCornerShape(14.dp)),shape=RoundedCornerShape(14.dp),tonalElevation=4.dp,shadowElevation=4.dp){
   Column(Modifier.padding(10.dp)){
    Row(verticalAlignment=androidx.compose.ui.Alignment.CenterVertically){
     Icon(Icons.Outlined.NotificationsNone,null,Modifier.size(18.dp))
     Text("Status and Actions",Modifier.weight(1f).padding(horizontal=8.dp),style=MaterialTheme.typography.labelMedium,maxLines=1)
     IconButton(modifier=Modifier.size(30.dp),onClick={minimized=!minimized}){Icon(if(minimized)Icons.Outlined.ExpandLess else Icons.Outlined.Minimize,if(minimized)"Expand status"else "Minimize status")}
     IconButton(modifier=Modifier.size(30.dp),onClick={closed=token}){Icon(Icons.Outlined.Close,"Close status")}
    }
    if(!minimized){
     activity.firstOrNull()?.second?.let{Text(it,style=MaterialTheme.typography.labelSmall)}
     if(message.isNotBlank())Text(message,style=MaterialTheme.typography.bodySmall,maxLines=3,overflow=androidx.compose.ui.text.style.TextOverflow.Ellipsis)
     if(activity.isNotEmpty())TextButton(onClick=open){Text("View activity · "+activity.size)}
    }
   }
  }
 }
}
