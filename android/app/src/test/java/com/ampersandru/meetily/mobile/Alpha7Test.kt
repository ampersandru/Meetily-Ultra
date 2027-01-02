package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
class Alpha7Test {
 @Test fun desktopJsonStringWordsSeekWithoutChangingCanonicalText(){
  val row=JSONObject().put("transcript","Hello, world!").put("words","""[{"wordID":"a","text":" Hello","startTime":1000,"endTime":1500},{"wordID":"b","text":" world","startTime":1500,"endTime":2100}]""")
  val tokens=TimedWords.tokens(row)
  assertEquals(2,tokens.size);assertEquals(1500,tokens[1].startMs);assertEquals(7,tokens[1].from)
  assertEquals("world",TimedWords.active(tokens,1700)?.text);assertEquals("Hello, world!",row.getString("transcript"))
 }
 @Test fun legacySnakeCaseTimingIsMillisecondsNotSeconds(){
  val row=JSONObject("""{"transcript":"Hello","words":[{"text":"Hello","start_time":1200,"end_time":1700}]}""")
  assertEquals(1200,TimedWords.tokens(row).first().startMs)
 }
 @Test fun missingOrCorruptTimingNeverFabricatesWordPositions(){
  for(raw in listOf("invalid","[null]","[]")){
   val row=JSONObject().put("transcript","A saved sentence.").put("words",raw)
   assertTrue(TimedWords.tokens(row).isEmpty())
  }
  val edited=JSONObject("""{"transcript":"Unrepresented Hello","words":[{"text":"Hello","startTime":1,"endTime":2}]}""")
  assertTrue(TimedWords.tokens(edited).isEmpty())
 }
 @Test fun multipleCaptureSourcesAreValidatedIndependentlyWithoutBroadeningOnFailure(){
  assertEquals(listOf(1,2),CaptureScope.matchingUids(listOf("a","b"),listOf(1,2),listOf(1,2)))
  assertTrue(runCatching{CaptureScope.matchingUids(listOf("a","b"),listOf(1,null),listOf(1,2))}.isFailure)
  assertTrue(runCatching{CaptureScope.matchingUids(listOf("a","b"),listOf(1,3),listOf(1,2))}.isFailure)
  assertTrue(CaptureScope.matchingUids(emptyList(),emptyList(),emptyList()).isEmpty())
 }
 @Test fun combinedPcmHasHeadroomAndPreservesSourceBuffers(){
  val system=shortArrayOf(32767,-32768,1000);val mic=shortArrayOf(32767,-32768,500)
  val mixed=SourceAudio.mix(system,mic,3,2)
  assertArrayEquals(shortArrayOf(32767,-32768,1000),mixed);assertEquals(500,mic[2].toInt())
  assertEquals(6,SourceAudio.bytes(mixed,3).size)
 }
 @Test fun sourceProvenanceIgnoresSilenceButNeverAttributesOverlappingInputs(){
  val timeline=SourceTimeline();timeline.add(0.0,1.0,"system");timeline.add(1.0,2.0,"silence");timeline.add(2.0,3.0,"system")
  assertEquals("system",timeline.source(0.0,3.0))
  timeline.add(3.0,4.0,"microphone");assertEquals("mixed",timeline.source(2.0,4.0))
  assertEquals("microphone",SourceAudio.role(0.0,0.05));assertEquals("mixed",SourceAudio.role(0.03,0.04))
 }
 @Test fun lateMeetingSourceLookupRetainsExactBoundaries(){
  val rows=JSONArray()
  for(i in 0 until 10000)rows.put(JSONObject().put("start",i.toDouble()).put("end",i+1.0).put("source",if(i%2==0)"system"else "microphone"))
  assertEquals("microphone",SourceAudio.source(rows,9999.0,10000.0));assertEquals("mixed",SourceAudio.source(rows,9998.5,9999.5))
 }

}
