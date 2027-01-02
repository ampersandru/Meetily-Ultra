package com.ampersandru.meetily.mobile
import org.json.*
object ServerRows {
 fun contact(row:JSONObject):JSONObject{
  val data=row.optJSONObject("data")?:row
  fun first(vararg keys:String)=keys.firstNotNullOfOrNull{key->data.optString(key).takeIf{it.isNotBlank()&&it!="null"}}
  return JSONObject(data.toString()).put("display_name",first("displayName","display_name","name")?:"Unnamed contact").put("id",row.optString("id",data.optString("id")))
 }
 fun participates(meeting:JSONObject,contact:JSONObject,allowName:Boolean):Boolean{
  val rows=meeting.optJSONObject("overview")?.optJSONArray("participants")?:JSONArray()
  for(i in 0 until rows.length()){
   val row=rows.getJSONObject(i);val id=row.optString("personId",row.optString("person_id")).takeIf{it.isNotBlank()&&it!="null"}
   if(id!=null){if(id==contact.optString("id"))return true;continue}
   if(allowName&&row.optString("speaker").equals(contact.optString("display_name"),true))return true
  }
  return false
 }
 fun title(row:JSONObject):String{
  val data=row.optJSONObject("data")
  return listOf(row.optString("title"),row.optString("name"),data?.optString("displayName"),data?.optString("display_name"),row.optString("displayName"),row.optString("display_name"),row.optString("meetingTitle"),row.optString("snippet")).firstOrNull{!it.isNullOrBlank()&&it!="null"}?:"Untitled"
 }
}
