package com.ampersandru.meetily.mobile

import android.content.Context
import androidx.work.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.Request
import java.io.File
import java.io.RandomAccessFile
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

data class ModelFile(val name:String,val url:String,val size:Long,val sha:String)
object EngineModels {
 val files=mapOf(
  "parakeet" to listOf(
   ModelFile("encoder.int8.onnx","https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0/encoder.int8.onnx",653312901,"75746d7d8c3c386eb12e4a853f97bc821c577f2635aba078777ed3466c5dfd2f"),
   ModelFile("decoder.int8.onnx","https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0/decoder.int8.onnx",11845274,"0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"),
   ModelFile("joiner.int8.onnx","https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0/joiner.int8.onnx",6355277,"cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"),
   ModelFile("tokens.txt","https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0/tokens.txt",93939,"d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d")
  ),
  "nemotron" to listOf(ModelFile("model.gguf","https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf/resolve/dfb4385f5adcd8a108821404b787dbf3835b4590/Nemotron-3-Diarization-Q8_0.gguf",108664384,"8bb6dbb3de10c94f2b413e83e0219f6a7c4a86e3a9be3074e2b46e17b9770028")),
  "cohere" to listOf(ModelFile("model.gguf","https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",527797280,"2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89"))
 )
 fun ready(context:Context,id:String):Boolean{
  val catalog=files[id]?:return false
  val dir=File(context.filesDir,"models/$id")
  return File(dir,"verified").isFile&&catalog.all{File(dir,it.name).length()==it.size}&&File(context.filesDir,"models/vad.bin").isFile
 }
 @Synchronized fun download(context:Context,id:String,stopped:()->Boolean,progress:(String)->Unit){
  val catalog=files[id]?:error("Unknown model")
  if(!File(context.filesDir,"models/vad.bin").isFile)Models.download(context,progress)
  val dir=File(context.filesDir,"models/$id").apply{mkdirs()}
  val client=okhttp3.OkHttpClient.Builder().readTimeout(120,TimeUnit.SECONDS).build()
  for(spec in catalog){
   if(stopped())error("Download paused")
   val dest=File(dir,spec.name)
   if(dest.length()==spec.size&&File(dir,"verified").isFile)continue
   val part=File(dir,spec.name+".part")
   var offset=part.length().takeIf{it in 1 until spec.size}?:0L
   require(dir.usableSpace>spec.size-offset+32*1024*1024){"Not enough free storage for model"}
   val req=Request.Builder().url(spec.url)
   if(offset>0)req.header("Range","bytes=$offset-")
   client.newCall(req.build()).execute().use{r->
    check(r.isSuccessful){"Model download failed ("+r.code+")"}
    if(r.code!=206)offset=0
    else check(r.header("Content-Range")?.startsWith("bytes $offset-")==true){"Invalid model download range"}
    RandomAccessFile(part,"rw").use{out->
     out.setLength(offset);out.seek(offset)
     r.body!!.byteStream().use{input->
      val buf=ByteArray(65536);var last=0L
      while(true){
       if(stopped())error("Download paused")
       val n=input.read(buf);if(n<0)break
       offset+=n;require(offset<=spec.size){"Model exceeds declared size"}
       out.write(buf,0,n)
       if(System.currentTimeMillis()-last>1000){progress("Downloading $id · "+(offset*100/spec.size)+"%");last=System.currentTimeMillis()}
      }
     }
     out.fd.sync()
    }
   }
   val digest=MessageDigest.getInstance("SHA-256")
   part.inputStream().use{input->val buf=ByteArray(65536);while(true){val n=input.read(buf);if(n<0)break;digest.update(buf,0,n)}}
   if(part.length()!=spec.size||digest.digest().joinToString(""){"%02x".format(it)}!=spec.sha){part.delete();error("Model checksum verification failed")}
   require(part.renameTo(dest)){"Cannot activate verified model"}
  }
  File(dir,"verified").writeText("1")
 }
}
class ModelDownloadWorker(context:Context,params:WorkerParameters):CoroutineWorker(context,params){
 override suspend fun doWork():Result=withContext(Dispatchers.IO){
  try {
   val id=inputData.getString("engine")?:error("Missing model")
   EngineModels.download(applicationContext,id,{isStopped}){message->setProgressAsync(workDataOf("message" to message))}
   Result.success(workDataOf("message" to "Model downloaded"))
  }catch(t:Throwable){if(runAttemptCount<4)Result.retry()else Result.failure(workDataOf("message" to (t.message?:"Download failed")))}
 }
}
