package com.ampersandru.meetily.mobile
import org.json.*
import java.time.*
import java.time.format.DateTimeFormatter
import java.util.Locale
object LibraryPresentation{
 fun instant(value:String):Instant?=runCatching{Instant.parse(value)}.getOrNull()?:runCatching{OffsetDateTime.parse(value).toInstant()}.getOrNull()?:runCatching{LocalDateTime.parse(value.replace(' ','T')).atZone(ZoneId.systemDefault()).toInstant()}.getOrNull()
 fun date(value:String)=instant(value)?.atZone(ZoneId.systemDefault())?.format(DateTimeFormatter.ofPattern("MMM d, h:mm a",Locale.getDefault()))?:value.take(32)
 fun duration(row:JSONObject):String{
  val seconds=if(row.has("duration_seconds"))row.optDouble("duration_seconds")else row.optLong("samples")/16000.0
  val minutes=(seconds/60).toInt().coerceAtLeast(0)
  return if(seconds>0&&minutes==0)"<1m"else if(minutes>=60)"${minutes/60}h ${minutes%60}m"else "${minutes}m"
 }
 fun brief(row:JSONObject):String{
  val content=row.optJSONObject("content")?:row;val meta=content.optJSONObject("metadata")?:JSONObject()
  val preview=meta.optJSONObject("summary_preview")?.optJSONObject("summary")?.optJSONArray("blocks")
  val saved=preview?.optJSONObject(0)?.optString("content").orEmpty()
  if(saved.isNotBlank())return saved.take(400)
  val summary=content.opt("summary")
  return (if(summary is JSONObject)summary.optString("brief",summary.optString("markdown"))else if(summary is String)summary else "").replace(Regex("[#*]"),"").trim().take(400)
 }
 fun initials(name:String)=name.trim().split(Regex("\\s+")).filter{it.isNotEmpty()}.take(2).joinToString(""){it.take(1).uppercase()}.ifBlank{"?"}
 fun enrich(rows:List<JSONObject>,meetings:List<JSONObject>,contacts:Boolean):List<JSONObject>{
  val names=rows.groupingBy{ServerRows.contact(it).optString("display_name").lowercase()}.eachCount()
  return rows.map{raw->
   val row=JSONObject(raw.toString());val contact=ServerRows.contact(row)
   val linked=meetings.filter{m->if(!contacts) SearchEvidence.groupMembers(listOf(row),row.optString("id"))?.contains(m.optString("id"))==true else{
    val transcript=m.optJSONArray("transcripts")?:JSONArray()
    val people=m.optJSONObject("metadata")?.optJSONArray("person_speakers")?:JSONArray()
    val explicitlyLinked=(0 until people.length()).any{val p=people.optJSONObject(it);p?.optString("personId",p.optString("person_id"))==contact.optString("id")}

    explicitlyLinked||(0 until transcript.length()).any{i->val t=transcript.getJSONObject(i);val id=t.optString("person_id",t.optString("personId"));if(id.isNotBlank())id==contact.optString("id")else t.optString("speaker").lowercase().let{label->label !in listOf("guest","you","microphone","device audio")&&!label.startsWith("speaker ")&&names[contact.optString("display_name").lowercase()]==1&&label.equals(contact.optString("display_name"),true)}}
   }}
   row.put("meeting_count",linked.size).put("last_meeting",linked.map{it.optString("created_at",it.optString("created"))}.maxOrNull()?:JSONObject.NULL)
  }
 }
}
