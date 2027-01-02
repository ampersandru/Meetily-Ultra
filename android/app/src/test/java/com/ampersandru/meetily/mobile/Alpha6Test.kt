package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
class Alpha6Test {
 @Test fun recognizedClusterNamesEveryShortTurnButKeepsManualAndOverlap(){
  val rows=JSONArray("""[{"speaker":"Speaker 1","transcript":"Yes","source":"Device audio"},{"speaker":"Speaker 1","transcript":"A longer turn","source":"Device audio"},{"speaker":"Speaker 1","speaker_assignment":"manual","person_id":"manual","transcript":"Protected"},{"speaker":"Speaker 1 + Speaker 2","transcript":"Overlap"}]""")
  val labels=VoiceLabels();labels.vote("Speaker 1",JSONObject("""{"person_id":"chris","name":"Chris"}"""));labels.apply(rows)
  assertEquals("Chris",rows.getJSONObject(0).getString("speaker"));assertEquals("Chris",rows.getJSONObject(1).getString("speaker"))
  assertEquals("Speaker 1",rows.getJSONObject(2).getString("speaker"));assertEquals("manual",rows.getJSONObject(2).getString("person_id"))
  assertEquals("Speaker 1 + Speaker 2",rows.getJSONObject(3).getString("speaker"));assertEquals("Yes",rows.getJSONObject(0).getString("transcript"))
  assertEquals("Device audio",rows.getJSONObject(0).getString("source"))
 }
 @Test fun conflictingRecognitionRetractsAutomaticClusterLabels(){
  val rows=JSONArray("""[{"speaker":"Speaker 1","transcript":"Test"}]""")
  val labels=VoiceLabels();labels.vote("Speaker 1",JSONObject("""{"person_id":"a","name":"Alice"}"""));labels.apply(rows)
  labels.vote("Speaker 1",JSONObject("""{"person_id":"b","name":"Bob"}"""));labels.apply(rows)
  assertEquals("Speaker 1",rows.getJSONObject(0).getString("speaker"));assertFalse(rows.getJSONObject(0).has("person_id"))
 }
 @Test fun revisedDiarizationNeverReusesIdentityForAnotherCluster(){
  val rows=JSONArray("""[{"speaker":"Speaker 1","transcript":"Hello"}]""")
  val labels=VoiceLabels();labels.vote("Speaker 1",JSONObject("""{"person_id":"a","name":"Alice","_voice_start":0,"_voice_end":5}"""))
  labels.apply(rows);assertEquals("Alice",rows.getJSONObject(0).getString("speaker"))
  labels.reconcile(listOf(SpeakerTurn(0.0,5.0,2)));labels.apply(rows)
  assertEquals("Speaker 1",rows.getJSONObject(0).getString("speaker"))
 }
 @Test fun bufferedFallbackIsOneWayAndRequiresMeasuredBacklog(){
  assertFalse(DiarizationPolicy.useBuffered(true,7.9));assertTrue(DiarizationPolicy.useBuffered(true,8.0))
  assertFalse(DiarizationPolicy.useBuffered(false,60.0));assertFalse(DiarizationPolicy.useBuffered(true,Double.NaN))
 }
 @Test fun wordHighlightUsesExactWordWindowIncludingPausedPosition(){
  val words=listOf(TimedToken("one",100,200,0,3),TimedToken("two",300,400,4,7))
  assertEquals("one",TimedWords.active(words,150)?.text);assertNull(TimedWords.active(words,250));assertNull(TimedWords.active(words,null))
 }
 @Test fun markdownRendersStructureAndInlineTextWithoutFetchingMedia(){
  assertEquals("h2",Markdown.lines("## Decisions").first().kind)
  assertEquals("• Send report",Markdown.lines("- Send report").first().text)
  assertEquals("A bold and italic word",Markdown.inline("A **bold** and *italic* word").text)
  assertEquals("Read docs",Markdown.inline("Read [docs](https://example.org)").text)
 }
 @Test fun meetingFiltersSortLatestFirstAndKeepPagesStable(){
  val rows=(1..25).map{JSONObject().put("title","Meeting "+it).put("created","2026-01-"+it.toString().padStart(2,'0')).put("metadata",JSONObject("""{"tags":["Design"]}"""))}
  val selected=MeetingBrowser.local(rows,"","design","latest")
  assertEquals(25,selected.size);assertEquals("Meeting 25",selected.first().getString("title"));assertEquals(5,selected.drop(20).size)
 }
}
