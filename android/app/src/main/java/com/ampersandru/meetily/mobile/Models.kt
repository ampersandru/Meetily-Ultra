package com.ampersandru.meetily.mobile

import android.content.Context
import java.io.File
import java.util.zip.GZIPInputStream
import java.security.MessageDigest
import okhttp3.Request

object Models {
 private const val revision="688bb321efd4609a4ff1378647faba0a6ce4e48e"
 fun ready(context:Context)=ready(context,"tinyasr")
 fun ready(context:Context,id:String):Boolean {
  if(id!="tinyasr")return EngineModels.ready(context,id)
  return File(context.filesDir,"models/tinyasr.tzf").isFile && File(context.filesDir,"models/vad.bin").isFile
 }
 @Synchronized fun download(context:Context,progress:(String)->Unit) {
  val dir=File(context.filesDir,"models").apply{mkdirs()}
  val specs=listOf(Triple("en-ru-uk.tzf.gz","tinyasr.tzf","5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),Triple("silero_vad.onnx.gz","vad.bin","4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"))
  // Public model downloads may redirect to Hugging Face's object storage. No session headers.
  val client=okhttp3.OkHttpClient.Builder().readTimeout(90,java.util.concurrent.TimeUnit.SECONDS).build()
  for((source,target,hash) in specs) {
   progress("Downloading "+source)
   val archive=File(dir,target+".gz.part");val output=File(dir,target+".part")
   try {
    client.newCall(Request.Builder().url("https://huggingface.co/TelegramMessenger/TinyASR/resolve/$revision/models/$source").build()).execute().use{r->
     check(r.isSuccessful){"Model download failed"}
     r.body!!.byteStream().use{input->archive.outputStream().use{out->val buf=ByteArray(65536);var total=0L;while(true){val n=input.read(buf);if(n<0)break;total+=n;require(total<50*1024*1024);out.write(buf,0,n)}}}
    }
    val digest=MessageDigest.getInstance("SHA-256");archive.inputStream().use{input->val buffer=ByteArray(65536);while(true){val n=input.read(buffer);if(n<0)break;digest.update(buffer,0,n)}}
    require(digest.digest().joinToString(""){"%02x".format(it)}==hash){"Model checksum mismatch"}
    GZIPInputStream(archive.inputStream()).use{input->output.outputStream().use{out->val buf=ByteArray(65536);var total=0L;while(true){val n=input.read(buf);if(n<0)break;total+=n;require(total<150*1024*1024);out.write(buf,0,n)}}}
    require(output.renameTo(File(dir,target))){"Cannot activate model"}
   }finally{archive.delete();output.delete()}
  }
  progress("TinyASR ready · English, Russian, Ukrainian")
 }
}
