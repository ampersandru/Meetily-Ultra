package com.ampersandru.meetily.mobile
import org.json.*
import org.junit.Assert.*
import org.junit.Test
class MobileParityTest{
 private fun rows()=JSONArray("""[{"id":"t","speaker":"Speaker 1","source":"Device audio","transcript":"Hello, world!","audio_start_time":1.2,"audio_end_time":2.5,"words":[{"text":"Hello,","start":1.2,"end":1.8},{"text":"world!","start":1.8,"end":2.5}]}]""")
 @Test fun phoneSecondTimingsBecomeNativeMillisecondsWithoutChangingText(){
  val original=rows();val normalized=TimedWords.normalize(original);val row=normalized.getJSONObject(0)
  assertEquals("Hello, world!",row.getString("transcript"));assertEquals(1200,row.getJSONArray("words").getJSONObject(0).getLong("startTime"))
  assertEquals(1800,TimedWords.tokens(row)[1].startMs);assertEquals(7,TimedWords.tokens(row)[1].from)
  assertFalse(original.getJSONObject(0).getJSONArray("words").getJSONObject(0).has("startTime"))
 }
 @Test fun transcriptOnlySummaryKeepsAudioLocalAndRejectsStaleResults(){
  val source=JSONObject().put("title","New meeting").put("transcripts",rows());val hash=TranscriptSnapshot.hash(source.getJSONArray("transcripts"))
  val result=JSONObject().put("source_hash",hash).put("title","Greeting").put("summary","A greeting.").put("metadata",JSONObject())
  val updated=TranscriptSnapshot.apply(source,result,hash)
  assertEquals("Greeting",updated.getString("title"));assertFalse(updated.optBoolean("uploaded"));assertFalse(updated.has("remote"))
  source.getJSONArray("transcripts").getJSONObject(0).put("transcript","Changed")
  assertTrue(runCatching{TranscriptSnapshot.apply(source,result,hash)}.isFailure)
 }
 @Test fun contactAssignmentRetainsTextWordTimesAndCaptureProvenance(){
  val data=JSONObject().put("transcripts",rows());val before=data.getJSONArray("transcripts").getJSONObject(0).getJSONArray("words").toString()
  SpeakerNames.assign(data,"Speaker 1","Alice","person-alice")
  val row=data.getJSONArray("transcripts").getJSONObject(0)
  assertEquals("Alice",row.getString("speaker"));assertEquals("Device audio",row.getString("source"));assertEquals(before,row.getJSONArray("words").toString())
  assertEquals("person-alice",row.getString("person_id"));assertEquals("manual",row.getString("speaker_assignment"))
 }
 @Test fun serverMirrorRefreshesTitleWithoutDiscardingOriginalRecordingState(){
  val local=JSONObject().put("title","New meeting").put("samples",32000).put("uploaded",true).put("destination","server|alice").put("transcripts",rows())
  val mirror=JSONObject("""{"id":"remote","title":"AI title","revision":4,"content":{"summary":"Summary","transcripts":[]}}""")
  val result=ServerSync.merge(local,mirror)
  assertEquals("AI title",result.getString("title"));assertEquals(32000,result.getLong("samples"));assertEquals(1,result.getJSONArray("transcripts").length());assertEquals("server|alice",result.getString("destination"))
 }
}
