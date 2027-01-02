package com.ampersandru.meetily.mobile
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.ClickableText
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp

data class MarkdownLine(val text:String,val kind:String)
object Markdown {
 fun lines(text:String):List<MarkdownLine>{
  var code=false
  return text.lines().map{line->
   if(line.trimStart().startsWith("```")){code=!code;MarkdownLine("","separator")}
   else if(code)MarkdownLine(line,"code")
   else when{
    line.startsWith("# ")->MarkdownLine(line.drop(2),"h1")
    line.startsWith("## ")->MarkdownLine(line.drop(3),"h2")
    line.startsWith("### ")->MarkdownLine(line.drop(4),"h3")
    line.startsWith("> ")->MarkdownLine(line.drop(2),"quote")
    line.matches(Regex("^\\s*[-*+] .*"))->MarkdownLine("• "+line.trimStart().drop(2),"list")
    else->MarkdownLine(line,"body")
   }
  }
 }
 fun inline(text:String):AnnotatedString=buildAnnotatedString{
  // Deliberately no HTML or automatic image fetching. Summary media remains private.
  val pattern=Regex("(\\*\\*|__)(.+?)\\1|`([^`]+)`|\\*([^*]+)\\*|\\[([^\\]]+)\\]\\((https?://[^\\s)]+)\\)")
  var cursor=0
  for(match in pattern.findAll(text)){
   append(text.substring(cursor,match.range.first))
   val begin=length;val value=match.groups[2]?.value?:match.groups[3]?.value?:match.groups[4]?.value?:match.groups[5]!!.value;append(value)
   addStyle(if(match.groups[2]!=null)SpanStyle(fontWeight=FontWeight.Bold)else if(match.groups[3]!=null)SpanStyle(fontFamily=FontFamily.Monospace)else if(match.groups[5]!=null)SpanStyle(textDecoration=TextDecoration.Underline)else SpanStyle(fontStyle=FontStyle.Italic),begin,length)
   if(match.groups[5]!=null)addStringAnnotation("URL",match.groups[6]!!.value,begin,length)
   cursor=match.range.last+1
  };append(text.substring(cursor))
 }
}
@Composable fun MarkdownSummary(text:String){
 val uri=LocalUriHandler.current
 Column(verticalArrangement=Arrangement.spacedBy(6.dp)){
  for(line in Markdown.lines(text)){
   if(line.kind=="separator")HorizontalDivider()
   else ClickableText(if(line.kind=="code")AnnotatedString(line.text)else Markdown.inline(line.text),style=when(line.kind){"h1"->MaterialTheme.typography.headlineSmall;"h2"->MaterialTheme.typography.titleLarge;"h3"->MaterialTheme.typography.titleMedium;"code"->MaterialTheme.typography.bodyMedium.copy(fontFamily=FontFamily.Monospace);else->MaterialTheme.typography.bodyMedium}.copy(color=if(line.kind=="quote")MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface),onClick={offset->if(line.kind!="code")Markdown.inline(line.text).getStringAnnotations("URL",offset,offset).firstOrNull()?.let{link->runCatching{val target=java.net.URI(link.item);if(target.host!=null&&target.userInfo==null&&target.scheme in listOf("https","http"))uri.openUri(link.item)}}})
  }
 }
}
