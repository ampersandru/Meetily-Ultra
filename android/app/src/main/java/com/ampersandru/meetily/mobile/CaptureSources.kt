package com.ampersandru.meetily.mobile
import android.content.SharedPreferences
import org.json.*
data class CaptureApp(val packageName:String,val uid:Int,val label:String)
object CaptureSources {
 fun load(prefs:SharedPreferences):List<CaptureApp>{
  val raw=prefs.getString("capture_apps",null)
  if(raw!=null){val array=runCatching{JSONArray(raw)}.getOrDefault(JSONArray());return (0 until array.length()).map{val row=array.getJSONObject(it);CaptureApp(row.getString("package"),row.getInt("uid"),row.getString("label"))}}
  val old=prefs.getString("capture_package",null)?:return emptyList()
  return listOf(CaptureApp(old,prefs.getInt("capture_uid",-1),prefs.getString("capture_label",old)!!))
 }
 fun save(prefs:SharedPreferences,apps:List<CaptureApp>){
  require(apps.size<=32)
  val array=JSONArray();apps.forEach{array.put(JSONObject().put("package",it.packageName).put("uid",it.uid).put("label",it.label))}
  prefs.edit().putString("capture_apps",array.toString()).remove("capture_package").remove("capture_uid").putString("capture_label",label(apps)).apply()
 }
 fun label(apps:List<CaptureApp>)=if(apps.isEmpty())"All permitted audio" else apps.joinToString(", "){it.label}
}
