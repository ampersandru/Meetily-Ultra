package com.ampersandru.meetily.mobile
import org.json.*
object PhoneSearch{
 fun results(meetings:List<JSONObject>,groups:List<JSONObject>,contacts:List<JSONObject>,query:String,types:Set<String>):List<JSONObject>{
  if(query.isBlank()||types.isEmpty())return emptyList()
  val output=mutableListOf<JSONObject>()
  for((kind,rows)in listOf("group" to groups,"person" to contacts))if(kind in types)output.addAll(DirectorySearch.results(JSONArray(rows),kind,query))
  for(m in meetings){
   fun add(kind:String,text:String,start:Double?=null){
    if(kind in types&&text.contains(query,true)&&output.size<200){
     val hit=JSONObject().put("id",m.getString("id")).put("meetingId",m.getString("id")).put("title",m.optString("title")).put("sourceType",kind).put("snippet",text.take(600))
     if(start!=null&&start.isFinite())hit.put("audioStartTime",start)
     output.add(hit)
    }
   }
   add("meeting",m.optString("title"))
   val rows=m.optJSONArray("transcripts")?:JSONArray()
   for(i in 0 until rows.length()){val t=rows.getJSONObject(i);add("transcript",t.optString("transcript"),t.optDouble("audio_start_time").takeIf{it.isFinite()})}
   val summary=m.opt("summary")
   add("summary",if(summary is JSONObject)summary.optString("markdown",summary.optString("brief"))else if(summary is String)summary else "")
   val notes=m.opt("notes");add("notes",if(notes is JSONObject)notes.optString("markdown",notes.optString("notes_markdown"))else if(notes is String)notes else "")
   val actions=m.optJSONObject("metadata")?.optJSONArray("action_items")?:JSONArray()
   for(i in 0 until actions.length()){val a=actions.getJSONObject(i);add("action",a.optString("text",a.optString("title")))}
   val marks=WorkspaceData.marks(m)
   for(i in 0 until marks.length()){val mark=marks.getJSONObject(i);add(if(mark.optString("kind")=="highlight")"highlight"else "bookmark",mark.optString("text",mark.optString("label")),mark.optDouble("audioTime").takeIf{it.isFinite()})}
  }
  return output.take(200)
 }
}
