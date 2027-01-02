package com.ampersandru.meetily.mobile
import org.json.*
object MeetingBrowser {
 fun tags(row:JSONObject):List<String>{
  val meta=row.optJSONObject("content")?.optJSONObject("metadata")?:row.optJSONObject("metadata")?:JSONObject()
  val blocks=meta.optJSONObject("summary_preview")?.optJSONObject("topics")?.optJSONArray("blocks")
  if(blocks!=null)return (0 until blocks.length()).mapNotNull{blocks.optJSONObject(it)?.optString("content")?.takeIf{v->v.isNotBlank()}}
  val tags=meta.optJSONArray("tags")?:row.optJSONObject("summary")?.optJSONArray("tags")?:JSONArray()
  return (0 until tags.length()).map{tags.optString(it)}.filter{it.isNotBlank()}
 }
 fun local(rows:List<JSONObject>,query:String,tag:String,sort:String):List<JSONObject>{
  val selected=rows.filter{it.optString("title").contains(query,true)&&(tag.isBlank()||tags(it).any{v->v.equals(tag,true)})}
  return when(sort){"oldest"->selected.sortedBy{it.optString("created",it.optString("created_at"))};"title"->selected.sortedBy{it.optString("title").lowercase()};"duration"->selected.sortedByDescending{it.optLong("samples")};else->selected.sortedByDescending{it.optString("created",it.optString("created_at"))}}
 }
}
