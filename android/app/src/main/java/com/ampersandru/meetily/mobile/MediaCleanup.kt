package com.ampersandru.meetily.mobile
import org.json.*
import java.io.File
import java.security.MessageDigest
object MediaCleanup {
 fun digest(file:File):String=file.inputStream().use{input->val d=MessageDigest.getInstance("SHA-256");val buf=ByteArray(65536);while(true){val n=input.read(buf);if(n<0)break;d.update(buf,0,n)};d.digest().joinToString(""){"%02x".format(it)}}
 fun verify(manifest:JSONObject,meeting:JSONObject){
  val plans=manifest.getJSONArray("assets");val assets=meeting.getJSONArray("assets")
  val originals=(0 until plans.length()).map{val p=plans.getJSONObject(it);TransferReceipt(p.getString("key"),p.getLong("size"),p.getString("sha256"),true)}
  val receipts=(0 until assets.length()).map{index->
   val a=assets.getJSONObject(index);val lineage=meeting.optJSONObject("content")?.optJSONObject("metadata")?.optJSONObject("audio_compression")?.optJSONObject(a.optString("id"))
   val plan=originals.firstOrNull{it.key==a.optString("key")}
   val converted=plan!=null&&lineage!=null&&lineage.optString("hash")==a.optString("sha256")&&lineage.optLong("size",-1)==a.optLong("size",-2)&&lineage.optString("originalHash")==plan.sha256&&lineage.optLong("originalSize",-1)==plan.size
   TransferReceipt(a.getString("key"),if(converted)plan!!.size else a.getLong("size"),if(converted)plan!!.sha256 else a.getString("sha256"),a.optBoolean("complete"))
  }
  TransferChecks.verify(originals,receipts)
 }
 @Synchronized fun remove(folder:File,manifest:JSONObject,meeting:JSONObject,audio:Boolean,attachments:Boolean,resume:Boolean,checkpoint:()->Unit,authorized:()->Boolean):Int{
  require(audio||attachments){"Select audio or attachments to remove"};verify(manifest,meeting)
  val root=folder.canonicalFile;val assets=manifest.getJSONArray("assets")
  val files=(0 until assets.length()).map{assets.getJSONObject(it)}.filter{val sound=it.optString("kind") in listOf("audio","microphone","system");if(sound)audio else attachments}.map{plan->
   val name=plan.getString("name");require(name.isNotBlank()&&File(name).name==name){"Invalid local media path"}
   val file=File(root,name).canonicalFile;require(file.parentFile==root&&file.name !in listOf("meeting.json","upload.json","photos.json")){"Invalid local media path"}
   if(file.exists())require(file.isFile&&file.length()==plan.getLong("size")&&digest(file)==plan.getString("sha256")){"Local media changed; original kept"}
   else require(resume){"Local media is missing before cleanup verification"}
   file
  }
  // Verify every selected file before deleting any; the receipt journal permits
  // an interrupted deletion to resume without touching unrelated files.
  require(authorized()){"Original server account required"};checkpoint()
  var removed=0
  for(file in files){require(authorized()){"Account changed; cleanup paused"};if(file.exists()){check(file.delete()){"Could not remove "+file.name};removed++}}
  return removed
 }
}
