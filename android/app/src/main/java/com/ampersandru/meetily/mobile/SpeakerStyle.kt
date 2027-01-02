package com.ampersandru.meetily.mobile
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.dp
object SpeakerStyle {
 fun hash(name:String):Long{var value=0L;for(c in name.trim().lowercase())value=(value*31+c.code)and 0xffffffffL;return value}
 fun index(name:String):Int{
  val number=Regex("(?i)^Speaker (\\d+)$").matchEntire(name.trim())?.groupValues?.get(1)?.toIntOrNull()
  return if(number!=null)(number-1).coerceAtLeast(0)%8 else (hash(name)%9).toInt()
 }
}
@Composable fun speakerColor(label:String):Color{
 if(label.equals("You",true)||label=="Microphone")return MaterialTheme.colorScheme.primary
 val light=MaterialTheme.colorScheme.surface.luminance()>0.5
 val colors=if(light)listOf(0xFF2F5ECF,0xFF0B6FA4,0xFF0F7A70,0xFF2E7D46,0xFFA86A06,0xFFC2570C,0xFFC0392B,0xFFB8306F,0xFF6D3FD1)else listOf(0xFF60A5FA,0xFF38BDF8,0xFF2DD4BF,0xFF4ADE80,0xFFFBBF24,0xFFFB923C,0xFFF87171,0xFFF472B6,0xFFA78BFA)
 val generic=label.matches(Regex("(?i)Speaker \\d+"))||label.equals("Guest",true)
 val index=if(generic)listOf(8,3,4,7,2,1,6,5)[if(label.equals("Guest",true))0 else SpeakerStyle.index(label)]else SpeakerStyle.index(label)
 return Color(colors[index])
}
@Composable fun SpeakerHeading(label:String,start:Double,enabled:Boolean=true,onClick:()->Unit){
 val parts=label.split(" + ").map{it to speakerColor(it)}
 Row(Modifier.fillMaxWidth().clickable(enabled=enabled,onClick=onClick),horizontalArrangement=Arrangement.spacedBy(8.dp)){
  Text(buildAnnotatedString{parts.forEachIndexed{index,(name,color)->if(index>0)append(" + ");val begin=length;append(name);addStyle(SpanStyle(color=color,fontWeight=FontWeight.Bold),begin,length)}},modifier=Modifier.weight(1f),style=MaterialTheme.typography.labelLarge)
  Text(mobileTime(start),color=MaterialTheme.colorScheme.onSurface.copy(alpha=0.6f),style=MaterialTheme.typography.labelSmall)
 }
}
