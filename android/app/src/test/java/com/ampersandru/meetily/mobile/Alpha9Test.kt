package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
import java.nio.file.Files
class Alpha9Test{
 @Test fun meetingScopeDoesNotBroadenToAnotherMeetingOrGroup(){
  val request=SearchEvidence.request("Roadmap","hybrid",meeting="one")
  assertEquals("one",request.getString("meetingId"));assertFalse(request.has("groupIds"))
  assertTrue(runCatching{SearchEvidence.request("Roadmap","hybrid","group",meeting="one")}.isFailure)
 }
 @Test fun presentationUsesSavedBriefAndReadableDuration(){
  val row=JSONObject("""{"duration_seconds":1860,"content":{"metadata":{"summary_preview":{"summary":{"blocks":[{"content":"A saved brief."}]}}}}}""")
  assertEquals("31m",LibraryPresentation.duration(row));assertEquals("A saved brief.",LibraryPresentation.brief(row))
  assertEquals("JS",LibraryPresentation.initials(" Jane Smith "))
  assertNotNull(LibraryPresentation.instant("2026-12-17T14:03:00Z"))
 }
 @Test fun contactCountsUseDistinctMeetingsExplicitIdentityAndUniqueNames(){
  val contacts=listOf(JSONObject("""{"id":"a","displayName":"Alice"}"""),JSONObject("""{"id":"b","displayName":"Bob"}"""),JSONObject("""{"id":"x","displayName":"Same"}"""),JSONObject("""{"id":"y","displayName":"Same"}"""))
  val meetings=listOf(JSONObject("""{"id":"one","created":"2026-01-01T00:00:00Z","transcripts":[{"speaker":"Alice","person_id":"a"},{"speaker":"Alice","person_id":"a"},{"speaker":"Bob","person_id":"a"},{"speaker":"Same"}]}"""),JSONObject("""{"id":"two","created":"2026-01-02T00:00:00Z","transcripts":[{"speaker":"Alice"}]}"""))
  val result=LibraryPresentation.enrich(contacts,meetings,true).associateBy{it.getString("id")}
  assertEquals(2,result.getValue("a").getInt("meeting_count"));assertEquals("2026-01-02T00:00:00Z",result.getValue("a").getString("last_meeting"))
  assertEquals(0,result.getValue("b").getInt("meeting_count"));assertEquals(0,result.getValue("x").getInt("meeting_count"))
 }
 @Test fun groupCountsDoNotIncludeUnlistedMeetings(){
  val groups=listOf(JSONObject("""{"id":"g","meeting_ids":["one"]}"""))
  val meetings=listOf(JSONObject("""{"id":"one","created":"2026-01-01"}"""),JSONObject("""{"id":"two","created":"2026-01-02"}"""))
  val result=LibraryPresentation.enrich(groups,meetings,false).single()
  assertEquals(1,result.getInt("meeting_count"));assertEquals("2026-01-01",result.getString("last_meeting"))
 }
 @Test fun waveformUsesRealPcmPeaksIncludingNegativeFullScale(){
  val file=Files.createTempFile("meetily-waveform-",".wav").toFile()
  try{
   val samples=ShortArray(32000);samples[1]=Short.MIN_VALUE;samples[16001]=16384
   file.writeBytes(ByteArray(44)+SourceAudio.bytes(samples,samples.size))
   val peaks=Waveforms.local(file);assertEquals(2,peaks.size);assertEquals(1f,peaks[0],0.0001f);assertEquals(0.5f,peaks[1],0.0001f)
   val bars=Waveforms.bars(List(1000){if(it==500)1f else 0f})
   assertEquals(100,bars.size);assertEquals(1f,bars.maxOrNull()!!,0f)
  }finally{file.delete()}
 }
 @Test fun waveformRejectsInvalidServerPeaks(){
  assertTrue(runCatching{Waveforms.parse("[1.1]")}.isFailure)
  assertEquals(listOf(0f,0.5f,1f),Waveforms.parse("[0,0.5,1]"))
 }
 @Test fun actionsOnlyCommitPreservesSummaryTitleAndRejectsStaleTranscript(){
  val current=JSONObject("""{"title":"Manual title","summary":"Original summary","transcripts":[{"transcript":"Send notes"}],"metadata":{"keep":true}}""")
  val hash=TranscriptSnapshot.hash(current.getJSONArray("transcripts"))
  val result=JSONObject().put("source_hash",hash).put("title","AI title").put("summary","New summary").put("metadata",JSONObject("""{"action_items":[{"text":"Send notes"}]}"""))
  val next=TranscriptSnapshot.applyActions(current,result,hash)
  assertEquals("Manual title",next.getString("title"));assertEquals("Original summary",next.getString("summary"));assertTrue(next.getJSONObject("metadata").getBoolean("keep"));assertEquals(1,next.getJSONObject("metadata").getJSONArray("action_items").length())
  current.put("transcripts",JSONArray("""[{"transcript":"Changed"}]"""))
  assertTrue(runCatching{TranscriptSnapshot.applyActions(current,result,hash)}.isFailure)
 }

 @Test fun activityReportsNewCompletionsWithoutReplayingHistoricalFailures(){
  val observer=ActivityUpdates()
  assertNull(observer.observe(listOf(ActivityUpdate("old","failed","Index","Old failure"),ActivityUpdate("new","running","Summary"))))
  assertEquals("Summary · done",observer.observe(listOf(ActivityUpdate("old","failed","Index","Old failure"),ActivityUpdate("new","done","Summary"))))
  assertNull(observer.observe(listOf(ActivityUpdate("new","done","Summary"))))
 }
 @Test fun failedActivityKeepsItsActualError(){
  val observer=ActivityUpdates()
  observer.observe(listOf(ActivityUpdate("job","enqueued","Transfer")))
  assertEquals("Transfer · failed · Wi-Fi unavailable",observer.observe(listOf(ActivityUpdate("job","failed","Transfer","Wi-Fi unavailable"))))
 }

}
