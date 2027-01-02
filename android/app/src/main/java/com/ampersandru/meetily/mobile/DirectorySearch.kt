package com.ampersandru.meetily.mobile
import org.json.*
object DirectorySearch{
 fun matches(row:JSONObject,kind:String,query:String):Boolean{
  val data=if(kind=="person")ServerRows.contact(row)else row
  val keys=if(kind=="person")listOf("display_name","name","email","company","role","jobTitle","phone")else listOf("name","title","description")
  return query.isBlank()||keys.any{data.optString(it).contains(query,true)}
 }
 fun results(rows:JSONArray,kind:String,query:String):List<JSONObject> =
  (0 until rows.length()).map{rows.getJSONObject(it)}.filter{matches(it,kind,query)}.map{row->
   JSONObject().put("id",row.getString("id")).put("sourceType",kind).put("title",if(kind=="person")ServerRows.contact(row).optString("display_name")else ServerRows.title(row)).put("snippet",if(kind=="person")"Contact"else "Group")
  }.take(100)
 fun remote(api:Api,query:String,mode:String,types:Set<String>):JSONArray{
  val found=JSONArray(api.raw("api/v1/search","POST",SearchEvidence.request(query,mode,types=types)))
  if(mode!="semantic"){
   if("group" in types)results(JSONArray(api.raw("api/v1/groups")),"group",query).forEach{found.put(it)}
   if("person" in types)results(JSONArray(api.raw("api/v1/workspace/contacts")),"person",query).forEach{found.put(it)}
  }
  return found
 }
}
