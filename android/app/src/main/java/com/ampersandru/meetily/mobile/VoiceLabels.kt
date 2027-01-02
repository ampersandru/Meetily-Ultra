package com.ampersandru.meetily.mobile
import org.json.*

/** Identity evidence is scoped to one diarization session, never a global speaker number. */
class VoiceLabels {
 private val accepted=mutableMapOf<String,JSONObject?>()
 private val invalidated=mutableSetOf<String>()
 @Synchronized fun vote(label:String,person:JSONObject){
  invalidated.remove(label)
  if(!accepted.containsKey(label))accepted[label]=JSONObject(person.toString())
  else if(accepted[label]?.optString("person_id")!=person.optString("person_id"))accepted[label]=null
 }
 @Synchronized fun reconcile(turns:List<SpeakerTurn>){
  val moved=accepted.filter{(label,person)->
   person!=null&&person.has("_voice_start")&&TurnAttribution.label(person.getDouble("_voice_start"),person.getDouble("_voice_end"),"Guest",turns)!=label
  }.keys.toList()
  for(label in moved){accepted.remove(label);invalidated.add(label)}
 }
 @Synchronized fun clear(){invalidated.addAll(accepted.keys);accepted.clear()}
 @Synchronized fun apply(rows:JSONArray){
  for(i in 0 until rows.length()){
   val row=rows.getJSONObject(i)
   if(row.optString("speaker_assignment").startsWith("manual"))continue
   val original=row.optString("diarization_speaker",row.optString("speaker"))
   if(!original.matches(Regex("Speaker [1-8]")))continue
   if(row.optString("person_id").isNotBlank()&&row.optString("speaker_assignment")!="server_voice_match_unconfirmed")continue
   val person=accepted[original]
   if(person!=null)row.put("diarization_speaker",original).put("speaker",person.getString("name")).put("person_id",person.getString("person_id")).put("speaker_assignment","server_voice_match_unconfirmed")
   else if((accepted.containsKey(original)||original in invalidated)&&row.optString("speaker_assignment")=="server_voice_match_unconfirmed"){
    row.put("speaker",original).remove("person_id");row.remove("speaker_assignment")
   }
  }
 }
}
