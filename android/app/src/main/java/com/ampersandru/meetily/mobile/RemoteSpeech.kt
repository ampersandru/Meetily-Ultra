package com.ampersandru.meetily.mobile
import org.json.*
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType
import java.nio.ByteBuffer
import java.nio.ByteOrder
class RemoteSpeech(private val session:Session):SpeechEngine{
 private var pending=FloatArray(0)
 private var offset=0.0
 override fun push(pcm:FloatArray):String{pending+=pcm;return if(pending.size>=80000)decode()else "[]"}
 override fun finish()=if(pending.isNotEmpty())decode()else "[]"
 private fun decode():String{
  val data=pending;pending=FloatArray(0)
  val bytes=ByteBuffer.allocate(44+data.size*2).order(ByteOrder.LITTLE_ENDIAN)
  bytes.put("RIFF".toByteArray()).putInt(36+data.size*2).put("WAVEfmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(16000).putInt(32000).putShort(2).putShort(16).put("data".toByteArray()).putInt(data.size*2)
  data.forEach{bytes.putShort((it.coerceIn(-1f,1f)*32767).toInt().toShort())}
  val value=Api(session).execute("api/v1/live/transcribe","POST",bytes.array().toRequestBody("audio/wav".toMediaType())).use{JSONObject(it.body!!.string())}
  val start=offset;offset+=data.size/16000.0
  val text=value.optString("text").trim()
  return if(text.isBlank())"[]" else JSONArray().put(JSONObject().put("type","commit").put("words",JSONArray().put(JSONObject().put("text",text).put("start",start).put("end",offset)))).toString()
 }
 override fun close(){}
}
