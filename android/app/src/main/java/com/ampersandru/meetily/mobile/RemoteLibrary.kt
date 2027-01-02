package com.ampersandru.meetily.mobile
import org.json.*
import java.net.URLEncoder
object RemoteLibrary{
 fun related(api:Api,contact:JSONObject,allowName:Boolean):JSONArray{
  val result=JSONArray();var next:String?=null;var pages=0
  do{
   val page=api.json("api/v1/meetings"+(next?.let{"?after="+URLEncoder.encode(it,"UTF-8")}?:""))
   val rows=page.getJSONArray("meetings")
   for(i in 0 until rows.length()){val m=rows.getJSONObject(i);if(ServerRows.participates(m,contact,allowName))result.put(m)}
   next=page.optString("next").takeIf{it.isNotBlank()&&it!="null"};pages++
  }while(next!=null&&pages<40)
  return result
 }
 fun toggleAction(api:Api,item:JSONObject){
  val id=item.getString("meetingId");val meeting=api.json("api/v1/meetings/$id")
  val content=meeting.getJSONObject("content");val metadata=content.getJSONObject("metadata")
  val rows=metadata.optJSONArray("action_items")?:error("Action no longer exists")
  val action=(0 until rows.length()).map{rows.getJSONObject(it)}.singleOrNull{it.optString("id")==item.optString("id")}?:error("Action changed; refresh")
  action.put("done",!item.optBoolean("done"))
  api.json("api/v1/meetings/$id","PUT",JSONObject().put("revision",meeting.getLong("revision")).put("title",meeting.getString("title")).put("group_id",meeting.opt("group_id")?:JSONObject.NULL).put("content",content))
 }
}
