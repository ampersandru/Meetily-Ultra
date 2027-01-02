package com.ampersandru.meetily.mobile
import android.content.Context
import android.util.AtomicFile
import org.json.*
import java.io.File
import java.util.UUID

class LocalWorkspace(private val context:Context){
 companion object{private val lock=Any()}
 private fun read():JSONObject{
  val file=AtomicFile(File(context.filesDir,"workspace.json"))
  return if(file.baseFile.exists()||File(context.filesDir,"workspace.json.bak").exists())file.openRead().bufferedReader().use{JSONObject(it.readText())}else JSONObject().put("groups",JSONArray()).put("contacts",JSONArray())
 }
 private fun mutate(block:(JSONObject)->Unit)=synchronized(lock){
  val value=read();block(value);val atomic=AtomicFile(File(context.filesDir,"workspace.json"));val out=atomic.startWrite()
  try{out.write(value.toString().toByteArray());atomic.finishWrite(out)}catch(t:Throwable){atomic.failWrite(out);throw t}
 }
 fun groups():List<JSONObject> = synchronized(lock){val rows=read().getJSONArray("groups");(0 until rows.length()).map{rows.getJSONObject(it)}}
 fun create(kind:String,name:String):String{
  val id=UUID.randomUUID().toString()
  require(kind in listOf("groups","contacts")&&name.isNotBlank())
  mutate{data->data.getJSONArray(kind).put(JSONObject().put("id",id).put("name",name.trim()).put("data",JSONObject().put("display_name",name.trim())).put("meeting_ids",JSONArray()))}
  return id
 }
 fun assign(groupId:String,meeting:String){
  mutate{data->val rows=data.getJSONArray("groups");for(i in 0 until rows.length()){val row=rows.getJSONObject(i);if(row.getString("id")==groupId){val ids=row.getJSONArray("meeting_ids");if((0 until ids.length()).none{ids.getString(it)==meeting})ids.put(meeting)}}}
 }
 fun meetings(group:String?=null):List<JSONObject>{
  val allGroups=groups()
  val ids=group?.let{g->allGroups.firstOrNull{it.getString("id")==g}?.getJSONArray("meeting_ids")?.let{a->(0 until a.length()).map{a.getString(it)}.toSet()}}
  return Store(context).folders().filter{ids==null||it.name in ids}.map{folder->
   val row=Store(context).read(folder)
   val names=allGroups.filter{g->val meetings=g.optJSONArray("meeting_ids")?:JSONArray();(0 until meetings.length()).any{meetings.optString(it)==folder.name}}.map{it.optString("name")}
   row.put("group_name",names.joinToString(" · "))
  }
 }
 fun contacts():List<JSONObject>{
  val saved=synchronized(lock){val rows=read().getJSONArray("contacts");(0 until rows.length()).map{rows.getJSONObject(it)}}.toMutableList()
  for(meeting in meetings()){
   val rows=meeting.optJSONArray("transcripts")?:continue
   for(i in 0 until rows.length()){
    val name=rows.getJSONObject(i).optString("speaker")
    if(name.isNotBlank()&&name !in listOf("Microphone","Device audio","Guest")&&!name.startsWith("Speaker ")&&saved.none{it.optString("name").equals(name,true)}){
     saved.add(JSONObject().put("id",name).put("name",name).put("data",JSONObject().put("display_name",name)))
    }
   }
  }
  return saved
 }
 fun search(query:String):List<JSONObject>{
  if(query.isBlank())return emptyList()
  return meetings().filter{meeting->meeting.optString("title").contains(query,true)||(meeting.optJSONArray("transcripts")?:JSONArray()).let{rows->(0 until rows.length()).any{rows.getJSONObject(it).optString("transcript").contains(query,true)}}}
 }
}
