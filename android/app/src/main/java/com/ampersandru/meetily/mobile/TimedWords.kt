package com.ampersandru.meetily.mobile
import org.json.*
data class TimedToken(val text:String,val startMs:Long,val endMs:Long,val from:Int,val until:Int)
object TimedWords{
 fun active(tokens:List<TimedToken>,positionMs:Long?)=positionMs?.let{at->tokens.firstOrNull{at>=it.startMs&&at<it.endMs}}
 fun normalize(rows:JSONArray):JSONArray{
  val result=JSONArray()
  for(i in 0 until rows.length()){
   val row=JSONObject(rows.getJSONObject(i).toString());var raw=row.opt("words")?:row.opt("word_timings")
   repeat(2){if(raw is String)raw=runCatching{org.json.JSONTokener(raw as String).nextValue()}.getOrNull()}
   val source=raw as? JSONArray?:JSONArray();val words=JSONArray()
   for(j in 0 until source.length()){
    val w=source.optJSONObject(j)?:continue
    val start=if(w.has("startTime"))w.optDouble("startTime",Double.NaN)else if(w.has("start_time"))w.optDouble("start_time",Double.NaN)else w.optDouble("start",Double.NaN)*1000
    val end=if(w.has("endTime"))w.optDouble("endTime",Double.NaN)else if(w.has("end_time"))w.optDouble("end_time",Double.NaN)else w.optDouble("end",Double.NaN)*1000
    if(!start.isFinite()||!end.isFinite()||start<0||end<start||end>604800000)continue
    words.put(JSONObject().put("wordID",w.optString("wordID",row.optString("id")+":word:"+j)).put("text",w.optString("text",w.optString("word"))).put("startTime",start.toLong()).put("endTime",end.toLong()))
   }
   row.put("words",words);result.put(row)
  }
  return result
 }
 fun tokens(row:JSONObject):List<TimedToken>{
  val normalized=normalize(JSONArray().put(row)).getJSONObject(0)
  val text=row.optString("transcript",row.optString("text"));val words=normalized.getJSONArray("words")
  if(words.length()==1&&words.getJSONObject(0).optString("text").trim().split(Regex("\\s+")).size>3)return emptyList()
  val result=mutableListOf<TimedToken>();var cursor=0
  for(i in 0 until words.length()){
   val w=words.getJSONObject(i);val word=w.getString("text").trim();if(word.isEmpty())continue
   val from=text.indexOf(word,cursor);if(from<0||!text.substring(cursor,from).matches(Regex("[\\s\\p{P}]*")))return emptyList()
   result.add(TimedToken(word,w.getLong("startTime"),w.getLong("endTime"),from,from+word.length));cursor=from+word.length
  }
  if(!text.substring(cursor).matches(Regex("[\\s\\p{P}]*")))return emptyList()
  return result
 }
}
