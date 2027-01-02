package com.ampersandru.meetily.mobile
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
fun sectionIcon(key:String):ImageVector=when(key){
 "Transcript"->Icons.Outlined.Notes;"Summary","Summaries"->Icons.Outlined.Description;"Bookmarks","Bookmarks/Highlights"->Icons.Outlined.BookmarkBorder
 "Search"->Icons.Outlined.Search;"Ask AI"->Icons.Outlined.AutoAwesome;"Attachments","Files"->Icons.Outlined.AttachFile
 "Recent Meetings"->Icons.Outlined.History;"Action Items"->Icons.Outlined.Checklist;"People"->Icons.Outlined.People
 "keyword","hybrid","semantic"->Icons.Outlined.Search;
 "tinyasr","parakeet","cohere"->Icons.Outlined.RecordVoiceOver;"Phone's AI endpoint"->Icons.Outlined.Cloud;
 "This phone"->Icons.Outlined.PhoneAndroid;"Meetily Server"->Icons.Outlined.Cloud;
 "Server connection","Connection"->Icons.Outlined.Dns;"General"->Icons.Outlined.Settings;"Transcription"->Icons.Outlined.RecordVoiceOver
 "Transfers"->Icons.Outlined.CloudUpload;"Local models"->Icons.Outlined.Memory;"Microphone"->Icons.Outlined.Mic
 "App Audio"->Icons.Outlined.Apps;"All Phone Audio"->Icons.Outlined.VolumeUp;else->Icons.Outlined.Tune
}
@Composable fun SectionSelector(labels:List<String>,selected:String,onSelect:(String)->Unit,compact:Boolean=false){
 Surface(shape=RoundedCornerShape(14.dp),border=BorderStroke(1.dp,MaterialTheme.colorScheme.outlineVariant),color=MaterialTheme.colorScheme.surfaceContainerLow){
  Row(Modifier.horizontalScroll(rememberScrollState()).padding(4.dp),horizontalArrangement=Arrangement.spacedBy(3.dp)){
   for(label in labels){
    val active=selected==label
    Surface(modifier=Modifier.clickable{onSelect(label)},shape=RoundedCornerShape(10.dp),
     color=if(active)MaterialTheme.colorScheme.surface else MaterialTheme.colorScheme.surfaceContainerLow,
     border=if(active)BorderStroke(1.dp,MaterialTheme.colorScheme.outlineVariant)else null){
     Row(Modifier.padding(horizontal=10.dp,vertical=9.dp),verticalAlignment=androidx.compose.ui.Alignment.CenterVertically,horizontalArrangement=Arrangement.spacedBy(6.dp)){
      Icon(sectionIcon(label),contentDescription=if(compact&&!active)label else null,modifier=Modifier.size(18.dp),tint=if(active)MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
      if(active||!compact)Text(if(label=="Server connection")"Connection"else label,style=MaterialTheme.typography.labelMedium,fontWeight=if(active)FontWeight.SemiBold else FontWeight.Normal)
     }
    }
   }
  }
 }
}
