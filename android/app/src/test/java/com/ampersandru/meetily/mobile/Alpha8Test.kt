package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
import kotlinx.coroutines.runBlocking
import okhttp3.mockwebserver.*
import okio.Buffer
import java.io.File
import java.io.RandomAccessFile
import java.nio.file.Files
class Alpha8Test{
 private val asset="36647d29-b08b-4e76-8fec-a0092125d2ea"
 @Test fun searchAndAskUseAnExplicitGroupWithoutUngroupedMeetings(){
  for(ask in listOf(false,true)){
   val body=SearchEvidence.request("Roadmap","semantic","group-a",ask)
   assertEquals("group-a",body.getJSONArray("groupIds").getString(0));assertFalse(body.getBoolean("includeUngrouped"))
   assertEquals("Roadmap",body.getString(if(ask)"question"else "query"))
  }
  assertTrue(SearchEvidence.request("Roadmap","hybrid").getBoolean("includeUngrouped"))
 }
 @Test fun emptyGroupNeverBroadensTheSearch(){
  assertTrue(runCatching{SearchEvidence.request("Roadmap","hybrid","")}.isFailure)
 }
 @Test fun previewRoutesUseTrustedAssetAndExplicitFrameIdentity(){
  assertEquals("api/v1/assets/$asset/content",SearchEvidence.previewPath(JSONObject().put("attachmentId",asset).put("sourceType","image")))
  val row=JSONObject().put("attachmentId",asset).put("sourceType","video").put("chunkId","$asset:frame:7").put("audioStartTime",30.0)
  assertEquals("api/v1/assets/$asset/frames/7",SearchEvidence.previewPath(row))
 }
 @Test fun previewNeverGuessesAFrameOrFollowsAnExternalUrl(){
  for(chunk in listOf("$asset:2","$asset:frame:0","other:frame:7")){
   assertNull(SearchEvidence.previewPath(JSONObject().put("attachmentId",asset).put("sourceType","video").put("chunkId",chunk).put("audioStartTime",15)))
  }
  assertNull(SearchEvidence.previewPath(JSONObject().put("attachmentId","https://other.invalid/image").put("sourceType","image")))
 }
 @Test fun deletedLocalGroupsCannotExposeTheWholePhoneLibrary(){
  val groups=listOf(JSONObject("""{"id":"a","meeting_ids":["one"]}"""))
  assertNull(SearchEvidence.groupMembers(groups,null))
  assertEquals(setOf("one"),SearchEvidence.groupMembers(groups,"a"))
  assertTrue(SearchEvidence.groupMembers(groups,"deleted")!!.isEmpty())
 }
 @Test fun binaryPreviewRequestsCarryAuthenticationAndKeepBytesIntact()=runBlocking{
  MockWebServer().use{server->
   server.start();val bytes=byteArrayOf(0,1,2,-1);server.enqueue(MockResponse().setBody(Buffer().write(bytes)))
   val api=Api(Session(server.url("/").toString(),"account","user","synthetic-token"))
   assertArrayEquals(bytes,api.bytesCancellable("api/v1/assets/$asset/content",32))
   val request=server.takeRequest();assertEquals("Bearer synthetic-token",request.getHeader("Authorization"));assertEquals("/api/v1/assets/$asset/content",request.path)
  }
 }
 @Test fun oversizedBinaryPreviewIsRejectedBeforeDecoding()=runBlocking{
  MockWebServer().use{server->
   server.start();server.enqueue(MockResponse().setBody(Buffer().write(ByteArray(33))))
   assertTrue(runCatching{Api(Session(server.url("/").toString(),"a","u","token")).bytesCancellable("api/v1/assets/$asset/content",32)}.isFailure)
  }
 }
 @Test fun microphoneOffOnOffRetainsTheFullCaptureTimelineAndOriginalSystemSamples(){
  val folder=Files.createTempDirectory("meetily-toggle-").toFile()
  try{
   val mixed=File(folder,"audio.wav");val system=File(folder,"system.wav");val microphone=File(folder,"microphone.wav")
   for(file in listOf(mixed,system,microphone))Wav.header(file,0)
   val sys=ShortArray(3200){1000};val mic=ShortArray(3200){2000}
   for(enabled in listOf(false,true,false)){
    val count=if(enabled)3200 else 0
    mixed.appendBytes(SourceAudio.bytes(SourceAudio.mix(sys,mic,3200,count),3200))
    system.appendBytes(SourceAudio.bytes(sys,3200));microphone.appendBytes(SourceAudio.bytes(if(enabled)mic else ShortArray(3200),3200))
   }
   for(file in listOf(mixed,system,microphone))Wav.header(file,9600*2L)
   assertEquals(44+9600*2L,mixed.length())
   assertEquals(0f,WavTail.read(microphone,0,3200).first(),0f)
   assertEquals(2000f/32768,WavTail.read(microphone,3200,6400).first(),0f)
   assertEquals(0f,WavTail.read(microphone,6400,9600).first(),0f)
   assertEquals(1000f/32768,WavTail.read(system,6400,9600).first(),0f)
  }finally{require(folder.name.startsWith("meetily-toggle-"));folder.deleteRecursively()}
 }
}
