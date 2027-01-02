package com.ampersandru.meetily.mobile
import kotlinx.coroutines.suspendCancellableCoroutine
import okhttp3.*
import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
object HttpAwait {
 suspend fun body(call:Call,limit:Long=2L*1024*1024):String=bytes(call,limit).toString(Charsets.UTF_8)
 suspend fun bytes(call:Call,limit:Long):ByteArray=suspendCancellableCoroutine{continuation->
  continuation.invokeOnCancellation{call.cancel()}
  call.enqueue(object:Callback{
   override fun onFailure(call:Call,e:IOException){if(continuation.isActive)continuation.resumeWithException(e)}
   override fun onResponse(call:Call,response:Response){
    try{
     val value=response.use{
      check(it.isSuccessful){if(it.code==401)"Session expired. Sign in again." else "Server request failed ("+it.code+")"}
      val source=it.body?.source()?:error("Empty server response")
      require(!source.request(limit+1)){"Server response too large"};source.readByteArray()
     }
     if(continuation.isActive)continuation.resume(value)
    }catch(t:Throwable){if(continuation.isActive)continuation.resumeWithException(t)}
   }
  })
 }
}
