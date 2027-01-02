package com.ampersandru.meetily.mobile
import org.json.*
import android.content.Context
import java.net.URLEncoder
object WorkspaceData{
 fun marks(content:JSONObject):JSONArray=content.optJSONObject("metadata")?.optJSONArray("annotations")?:content.optJSONArray("annotations")?:JSONArray()
 fun localGroup(context:Context,id:String,name:String):JSONObject{
  val ws=LocalWorkspace(context);val meetings=ws.meetings(id).sortedByDescending{it.optString("created")};val marks=JSONArray();val actions=JSONArray();val assets=JSONArray()
  for(m in meetings){
   val photos=MeetingPhotos.list(Store(context).folder(m.getString("id")))
   for(i in 0 until photos.length()){val photo=photos.getJSONObject(i);assets.put(JSONObject(photo.toString()).put("kind","image").put("local_meeting",m.getString("id")).put("complete",true))}

   val list=WorkspaceData.marks(m);for(i in 0 until list.length())marks.put(JSONObject(list.getJSONObject(i).toString()).put("meetingId",m.getString("id")).put("meetingTitle",m.optString("title")))
   val tasks=m.optJSONObject("metadata")?.optJSONArray("action_items")?:JSONArray()
   for(i in 0 until tasks.length())actions.put(JSONObject(tasks.getJSONObject(i).toString()).put("meetingId",m.getString("id")).put("meetingTitle",m.optString("title")))
  }
  val contacts=LibraryPresentation.enrich(ws.contacts(),meetings,true).filter{it.optInt("meeting_count")>0}
  return JSONObject().put("id",id).put("title",name).put("_group",id).put("_meetings",JSONArray(meetings.take(20))).put("_marks",marks).put("_actions",actions).put("_people",JSONArray(contacts)).put("_assets",assets)
 }
 fun remoteGroup(api:Api,id:String,name:String):JSONObject{
  val group=URLEncoder.encode(id,"UTF-8")
  val meetings=api.json("api/v1/mobile/meetings?group=$group&sort=latest").getJSONArray("meetings")
  val stats=api.json("api/v1/mobile/overview?group=$group").getJSONObject("contacts")
  val contacts=JSONArray(api.raw("api/v1/workspace/contacts"));val people=JSONArray()
  for(i in 0 until contacts.length()){val row=contacts.getJSONObject(i);val activity=stats.optJSONObject(row.getString("id"))?:continue;if(activity.optInt("meeting_count")>0)people.put(JSONObject(row.toString()).put("meeting_count",activity.optInt("meeting_count")).put("last_meeting",activity.opt("last_meeting")))}
  return JSONObject().put("id",id).put("title",name).put("_group",id).put("_meetings",meetings)
   .put("_marks",JSONArray(api.raw("api/v1/groups/$group/annotations"))).put("_actions",JSONArray(api.raw("api/v1/actions?group=$group")))
   .put("_people",people).put("_assets",JSONArray(api.raw("api/v1/assets?group=$group")))
 }
 fun jobLabel(kind:String)=when(kind){"stt"->"Transcribing";"summary"->"Summarizing";"action_items"->"Creating action items";"embed"->"Indexing";"voice"->"Matching voices";"compress"->"Compressing audio";else->kind.replaceFirstChar{it.uppercase()}}
}
