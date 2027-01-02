package com.ampersandru.meetily.mobile
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
@Composable fun LibraryRow(row:org.json.JSONObject,tab:String){
 val name=if(tab=="Contacts")ServerRows.contact(row).optString("display_name")else ServerRows.title(row)
 Row(Modifier.fillMaxWidth(),verticalAlignment=androidx.compose.ui.Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(12.dp)){
  if(tab=="Contacts")Box(Modifier.size(38.dp).background(speakerColor(name).copy(alpha=0.13f),CircleShape),contentAlignment=androidx.compose.ui.Alignment.Center){
   Text(LibraryPresentation.initials(name),color=speakerColor(name),style=MaterialTheme.typography.labelLarge)
  }
  Column(Modifier.weight(1f),verticalArrangement=Arrangement.spacedBy(5.dp)){
   Text(name,style=MaterialTheme.typography.titleMedium)
   if(tab=="Meetings"){
    val brief=LibraryPresentation.brief(row);if(brief.isNotBlank())Text(brief,maxLines=3,style=MaterialTheme.typography.bodySmall,color=MaterialTheme.colorScheme.onSurfaceVariant)
    Row(Modifier.fillMaxWidth(),horizontalArrangement=Arrangement.SpaceBetween){
     Text(LibraryPresentation.date(row.optString("created_at",row.optString("created"))),style=MaterialTheme.typography.labelSmall)
     Text(LibraryPresentation.duration(row),style=MaterialTheme.typography.labelSmall)
    }
   }else{
    val count=row.optInt("meeting_count",-1)
    Text(if(count>=0)"$count "+if(count==1)"meeting"else "meetings"else "Meeting activity unavailable",style=MaterialTheme.typography.bodySmall)
    row.optString("last_meeting").takeIf{it.isNotBlank()&&it!="null"}?.let{Text("Last · "+LibraryPresentation.date(it),style=MaterialTheme.typography.labelSmall)}
   }
  }
 }
}
