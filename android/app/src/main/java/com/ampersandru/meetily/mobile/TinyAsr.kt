package com.ampersandru.meetily.mobile

class TinyAsr {
 companion object { init { System.loadLibrary("meetily_asr") } }
 external fun open(model:String,vad:String,language:String):Long
 external fun push(handle:Long,pcm:FloatArray):String
 external fun finish(handle:Long):String
 external fun close(handle:Long)
}

object NativeJobs { val slot=java.util.concurrent.Semaphore(1) }
