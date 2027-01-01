package com.ampersandru.meetily.mobile

import android.content.Context
import com.k2fsa.sherpa.onnx.*
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

interface SpeechEngine:AutoCloseable {
 fun push(pcm:FloatArray):String
 fun finish():String
 companion object {
  fun open(context:Context,id:String,language:String):SpeechEngine {
   require(id in listOf("tinyasr","parakeet","cohere")){"Unknown transcription engine"}
   check(Models.ready(context,id)){"Download the selected model first"}
   if(id=="cohere")require(language in listOf("en","fr","de","es","it","pt","el","nl","pl","ar","ja","ko","zh","vi")){"Choose a supported Cohere language"}
   return when(id){
    "parakeet"->VadEngine(context,ParakeetDecoder(context))
    "cohere"->VadEngine(context,CohereDecoder(context,language))
    else->TinyEngine(context,language)
   }
  }
 }
}
private class TinyEngine(context:Context,language:String):SpeechEngine {
 private val native=TinyAsr()
 private val handle=native.open(File(context.filesDir,"models/tinyasr.tzf").path,File(context.filesDir,"models/vad.bin").path,language)
 override fun push(pcm:FloatArray)=native.push(handle,pcm)
 override fun finish()=native.finish(handle)
 override fun close()=native.close(handle)
}
private interface SegmentDecoder:AutoCloseable {
 fun decode(samples:FloatArray):JSONObject
}
private class ParakeetDecoder(context:Context):SegmentDecoder {
 private val dir=File(context.filesDir,"models/parakeet")
 private val recognizer=OfflineRecognizer(config=OfflineRecognizerConfig(
  featConfig=FeatureConfig(sampleRate=16000,featureDim=80),
  modelConfig=OfflineModelConfig(transducer=OfflineTransducerModelConfig(
   encoder=File(dir,"encoder.int8.onnx").path,decoder=File(dir,"decoder.int8.onnx").path,joiner=File(dir,"joiner.int8.onnx").path),
   tokens=File(dir,"tokens.txt").path,numThreads=2,provider="cpu",modelType="nemo_transducer")
 ))
 override fun decode(samples:FloatArray):JSONObject {
  val stream=recognizer.createStream()
  return try {
   stream.acceptWaveform(samples,16000);recognizer.decode(stream)
   val result=recognizer.getResult(stream)
   val words=JSONArray()
   // The runtime returns subword tokens. Do not present them as aligned words.
   // Segment bounds are authoritative even when a backend has no word alignment.
   JSONObject().put("text",result.text).put("words",words)
  }finally{stream.release()}
 }
 override fun close()=recognizer.release()
}
private class CohereDecoder(context:Context,private val language:String):SegmentDecoder {
 private val native=CohereNative()
 private val handle=native.open(File(context.filesDir,"models/cohere/model.gguf").path)
 override fun decode(samples:FloatArray)=JSONObject(native.decode(handle,samples,language))
 override fun close()=native.close(handle)
}
private class VadEngine(context:Context,private val decoder:SegmentDecoder):SpeechEngine {
 private val vad=try{Vad(config=VadModelConfig(sileroVadModelConfig=SileroVadModelConfig(
  model=File(context.filesDir,"models/vad.bin").path,minSilenceDuration=0.6f,minSpeechDuration=0.25f,maxSpeechDuration=12f
 ),numThreads=1,sampleRate=16000))}catch(t:Throwable){decoder.close();throw t}
 private var sequence=0
 override fun push(pcm:FloatArray):String {vad.acceptWaveform(pcm);return drain()}
 override fun finish():String {vad.flush();return drain()}
 private fun drain():String {
  val events=JSONArray()
  while(!vad.empty()){
   val segment=vad.front()
   try {
    require(segment.samples.size<=16*16000){"Speech segment exceeds inference limit"}
    val result=decoder.decode(segment.samples)
    val text=result.optString("text").trim()
    if(text.isNotEmpty()){
     val start=segment.start/16000.0
     val end=(segment.start+segment.samples.size)/16000.0
     val words=result.optJSONArray("words")?:JSONArray()
     if(words.length()==0)words.put(JSONObject().put("text",text).put("start",start).put("end",end))
     else for(i in 0 until words.length()){
      val word=words.getJSONObject(i)
      word.put("start",start+word.getDouble("start"));word.put("end",start+word.getDouble("end"))
     }
     events.put(JSONObject().put("type","commit").put("words",words).put("segment",sequence++))
    }
   }finally{vad.pop()}
  }
  return events.toString()
 }
 override fun close(){try{vad.release()}finally{decoder.close()}}
}
class CohereNative {
 companion object { init{System.loadLibrary("meetily_cohere")} }
 external fun open(path:String):Long
 external fun decode(handle:Long,pcm:FloatArray,language:String):String
 external fun close(handle:Long)
}
