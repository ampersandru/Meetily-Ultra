package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import org.json.*
import java.io.File
import java.nio.file.Files
class MediaCleanupTest{
 private fun fixture(block:(File,JSONObject,JSONObject)->Unit){
  val root=Files.createTempDirectory("meetily-cleanup-").toFile()
  try{
   File(root,"audio.wav").writeText("synthetic audio bytes");File(root,"photo.jpg").writeText("synthetic image bytes");File(root,"meeting.json").writeText("kept metadata")
   val assets=JSONArray()
   for((key,name,kind)in listOf(Triple("audio","audio.wav","audio"),Triple("photo","photo.jpg","image"))){
    val f=File(root,name);assets.put(JSONObject().put("id",key).put("key",key).put("name",name).put("kind",kind).put("size",f.length()).put("sha256",MediaCleanup.digest(f)).put("complete",true))
   }
   block(root,JSONObject().put("assets",JSONArray(assets.toString())),JSONObject().put("assets",assets).put("content",JSONObject()))
  }finally{require(root.name.startsWith("meetily-cleanup-")&&requireNotNull(root.parentFile).canonicalFile==File(requireNotNull(System.getProperty("java.io.tmpdir"))).canonicalFile);root.deleteRecursively()}
 }
 @Test fun verifiedCleanupRemovesOnlySelectedMediaAndRetainsMetadata(){fixture{root,manifest,remote->
  var checkpoint=false
  assertEquals(1,MediaCleanup.remove(root,manifest,remote,true,false,false,{checkpoint=true},{true}))
  assertTrue(checkpoint);assertFalse(File(root,"audio.wav").exists());assertTrue(File(root,"photo.jpg").exists());assertTrue(File(root,"meeting.json").exists())
 }}
 @Test fun changedSourceIsNeverDeleted(){fixture{root,manifest,remote->
  File(root,"audio.wav").appendText("changed")
  assertTrue(runCatching{MediaCleanup.remove(root,manifest,remote,true,true,false,{fail("Unexpected checkpoint")},{true})}.isFailure)
  assertTrue(File(root,"audio.wav").exists());assertTrue(File(root,"photo.jpg").exists())
 }}
 @Test fun incompleteRemoteAssetPreventsAllRemoval(){fixture{root,manifest,remote->
  remote.getJSONArray("assets").getJSONObject(1).put("complete",false)
  assertTrue(runCatching{MediaCleanup.remove(root,manifest,remote,true,false,false,{},{true})}.isFailure)
  assertTrue(File(root,"audio.wav").exists())
 }}
 @Test fun pathTraversalIsRejected(){fixture{root,manifest,remote->
  manifest.getJSONArray("assets").getJSONObject(0).put("name","../outside")
  assertTrue(runCatching{MediaCleanup.remove(root,manifest,remote,true,false,false,{},{true})}.isFailure)
  assertTrue(File(root,"audio.wav").exists())
 }}
 @Test fun verifiedOpusLineageAcceptsOnlyMatchingCurrentAndOriginalHashes(){fixture{root,manifest,remote->
  val original=manifest.getJSONArray("assets").getJSONObject(0);val current=remote.getJSONArray("assets").getJSONObject(0)
  current.put("size",7).put("sha256","compressed")
  val lineage=JSONObject().put("originalSize",original.getLong("size")).put("originalHash",original.getString("sha256")).put("size",7).put("hash","compressed")
  remote.put("content",JSONObject().put("metadata",JSONObject().put("audio_compression",JSONObject().put("audio",lineage))))
  MediaCleanup.verify(manifest,remote);lineage.put("hash","wrong")
  assertTrue(runCatching{MediaCleanup.verify(manifest,remote)}.isFailure);assertTrue(File(root,"audio.wav").exists())
 }}
 @Test fun interruptedCleanupResumesIdempotentlyFromItsReceipt(){fixture{root,manifest,remote->
  var checks=0;var checkpoint=false
  assertTrue(runCatching{MediaCleanup.remove(root,manifest,remote,true,true,false,{checkpoint=true},{++checks<3})}.isFailure)
  assertTrue(checkpoint);assertFalse(File(root,"audio.wav").exists());assertTrue(File(root,"photo.jpg").exists())
  assertEquals(1,MediaCleanup.remove(root,manifest,remote,true,true,true,{},{true}))
  assertTrue(File(root,"meeting.json").exists())
 }}
}
