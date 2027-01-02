package com.ampersandru.meetily.mobile
import org.json.*
import java.util.UUID
object SearchEvidence {
 fun request(text:String,mode:String,group:String?=null,ask:Boolean=false,meeting:String?=null,types:Set<String>?=null):JSONObject{
  require(group==null||meeting==null)
  require(text.isNotBlank()&&text.length<=4000)
  require(mode in listOf("keyword","hybrid","semantic"))
  val result=JSONObject().put(if(ask)"question"else "query",text).put("mode",mode).put("includeUngrouped",group==null)
  if(group!=null){require(group.isNotBlank()&&group.length<=128);result.put("groupIds",JSONArray().put(group))}
  if(meeting!=null){require(meeting.isNotBlank()&&meeting.length<=128);result.put("meetingId",meeting)}
  if(types!=null){require(SearchKinds.all.containsAll(types));result.put("sourceKinds",JSONArray(types.toList()))}
  return result
 }
 fun previewPath(row:JSONObject):String?{
  val id=row.optString("attachmentId").takeIf{runCatching{UUID.fromString(it).toString()==it}.getOrDefault(false)}?:return null
  return when(row.optString("sourceType")){
   "image"->"api/v1/assets/$id/content"
   "video"->{
    val chunk=row.optString("chunkId");val prefix="$id:frame:"
    if(!chunk.startsWith(prefix))return null
    val index=chunk.removePrefix(prefix).toIntOrNull()?.takeIf{it in 1..20000}?:return null
    "api/v1/assets/$id/frames/$index"
   }
   else->null
  }
 }
 fun groupMembers(groups:List<JSONObject>,group:String?):Set<String>?{
  if(group==null)return null
  val row=groups.firstOrNull{it.optString("id")==group}?:return emptySet()
  val ids=row.optJSONArray("meeting_ids")?:return emptySet()
  return (0 until ids.length()).map{ids.getString(it)}.toSet()
 }
 fun local(rows:List<JSONObject>,query:String)=rows.filter{m->m.optString("title").contains(query,true)||(m.optJSONArray("transcripts")?:JSONArray()).let{list->(0 until list.length()).any{list.optJSONObject(it)?.optString("transcript")?.contains(query,true)==true}}}
}
