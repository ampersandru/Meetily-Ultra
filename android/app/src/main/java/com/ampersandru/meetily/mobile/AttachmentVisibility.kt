package com.ampersandru.meetily.mobile
import org.json.*
object AttachmentVisibility{
 private val sidecars=setOf("metadata.json","transcript.json","transcripts.json","transcript.txt")
 fun visible(asset:JSONObject):Boolean{
  val kind=asset.optString("kind");val name=asset.optString("name").lowercase()
  return kind in setOf("attachment","image","video")&&!(name in sidecars&&asset.optString("key")==asset.optString("name"))
 }
 fun filter(rows:JSONArray):JSONArray=JSONArray((0 until rows.length()).map{rows.getJSONObject(it)}.filter{visible(it)})
}
