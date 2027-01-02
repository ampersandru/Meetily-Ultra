package com.ampersandru.meetily.mobile
import org.json.*
object SpeakerNames{
 fun project(rows:JSONArray,old:JSONArray){
  for(i in 0 until rows.length()){
   val row=rows.getJSONObject(i);val start=row.optDouble("audio_start_time");val end=row.optDouble("audio_end_time")
   val matches=(0 until old.length()).map{old.getJSONObject(it)}.filter{it.optDouble("audio_start_time",Double.POSITIVE_INFINITY)<end&&it.optDouble("audio_end_time",0.0)>start}
   val names=matches.map{it.optString("speaker")}.distinct()
   if(names.size==1&&matches.isNotEmpty()&&matches.all{it.optString("speaker_assignment")=="manual"}){
    val covered=matches.sumOf{maxOf(0.0,minOf(end,it.optDouble("audio_end_time"))-maxOf(start,it.optDouble("audio_start_time")))}
    if(covered>=0.8*(end-start)){row.put("speaker",names.first()).put("speaker_assignment","manual");matches.first().optString("person_id").takeIf{it.isNotBlank()}?.let{row.put("person_id",it)}}
   }
  }
 }

 fun assign(data:JSONObject,old:String,name:String,personId:String?):JSONObject{
  require(name.isNotBlank())
  val rows=data.optJSONArray("transcripts")?:JSONArray()
  for(i in 0 until rows.length()){
   val row=rows.getJSONObject(i)
   if(row.optString("speaker")==old){row.put("speaker",name).put("speaker_assignment","manual");if(personId.isNullOrBlank()){row.remove("person_id");row.remove("personId")}else{row.put("person_id",personId).put("personId",personId)}}
  }
  val metadata=data.optJSONObject("metadata")?:JSONObject();val before=metadata.optJSONArray("person_speakers")?:JSONArray();val links=JSONArray()
  for(i in 0 until before.length()){val link=before.getJSONObject(i);if(link.optString("speakerLabel",link.optString("speaker_label"))!=old)links.put(link)}
  if(!personId.isNullOrBlank())links.put(JSONObject().put("speakerLabel",name).put("personId",personId))
  data.put("transcripts",rows).put("metadata",metadata.put("person_speakers",links));return data
 }
}
