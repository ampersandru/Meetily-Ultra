package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
class Alpha10Test{
 @Test fun recordingAssetsAreNotUserAttachments(){
  for(kind in listOf("audio","system","microphone","recording_metadata"))assertFalse(AttachmentVisibility.visible(JSONObject().put("kind",kind).put("name","audio.wav")))
  assertFalse(AttachmentVisibility.visible(JSONObject("""{"kind":"attachment","name":"metadata.json","key":"metadata.json"}""")))
  assertTrue(AttachmentVisibility.visible(JSONObject("""{"kind":"attachment","name":"metadata.json","key":"attachment:one"}""")))
  for(kind in listOf("image","video","attachment"))assertTrue(AttachmentVisibility.visible(JSONObject().put("kind",kind).put("name","user-file")))
 }
 @Test fun searchTypesUseTheServerContractAndRetainMeetingScope(){
  val result=SearchEvidence.request("notes","keyword",meeting="one",types=setOf("transcript","bookmark"))
  assertEquals("one",result.getString("meetingId"));assertEquals(2,result.getJSONArray("sourceKinds").length())
  assertEquals(0,SearchEvidence.request("notes","hybrid",types=emptySet()).getJSONArray("sourceKinds").length())
  assertTrue(runCatching{SearchEvidence.request("notes","hybrid",types=setOf("unknown"))}.isFailure)
  assertEquals(12,SearchKinds.all.size)
 }
 @Test fun directoryFiltersSearchNamesAndContactDetailsWithoutMeetingEvidence(){
  val person=JSONObject("""{"id":"one","data":{"displayName":"Alice","company":"Boston Lab","email":"alice@example.test"}}""")
  assertTrue(DirectorySearch.matches(person,"person","Boston"))
  assertFalse(DirectorySearch.matches(person,"person","unrelated"))
  val found=DirectorySearch.results(JSONArray().put(person),"person","alice")
  assertEquals("person",found.single().getString("sourceType"))
  assertEquals("Alice",found.single().getString("title"));assertFalse(found.single().has("meetingId"))
 }

 @Test fun phoneSearchTypesSeparateTranscriptFromSummaryAndDirectoryMatches(){
  val meeting=JSONObject("""{"id":"m","title":"Weekly check-in","transcripts":[{"transcript":"Boston plan"}],"summary":"Shipping tomorrow"}""")
  val contacts=listOf(JSONObject("""{"id":"p","name":"Boston Team"}"""))
  val found=PhoneSearch.results(listOf(meeting),emptyList(),contacts,"Boston",setOf("person","transcript"))
  assertEquals(setOf("person","transcript"),found.map{it.getString("sourceType")}.toSet())
  assertTrue(PhoneSearch.results(listOf(meeting),emptyList(),contacts,"Boston",setOf("summary")).isEmpty())
  assertTrue(PhoneSearch.results(listOf(meeting),emptyList(),contacts,"Boston",emptySet()).isEmpty())
 }

}
