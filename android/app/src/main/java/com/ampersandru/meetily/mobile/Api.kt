package com.ampersandru.meetily.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.*
import okhttp3.*
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.MediaType.Companion.toMediaType
import java.net.URI
import java.security.KeyStore
import java.util.concurrent.TimeUnit
import javax.crypto.*

data class Session(val address:String,val user:String,val username:String,val token:String) {
 fun json()=JSONObject().put("address",address).put("user",user).put("username",username).put("token",token)
 companion object { fun from(v:JSONObject)=Session(v.getString("address"),v.getString("user"),v.getString("username"),v.getString("token")) }
}
class Vault(context:Context,slot:String="credentials") {
 private val prefs=context.getSharedPreferences(slot,Context.MODE_PRIVATE)
 private fun key():java.security.Key {
  val store=KeyStore.getInstance("AndroidKeyStore").apply{load(null)}
  return store.getKey("meetily-session",null)?:KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore").run{
   init(KeyGenParameterSpec.Builder("meetily-session",KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());generateKey()
  }
 }
 // A completed sign-out must remove the persisted token before the UI acknowledges it.
 @android.annotation.SuppressLint("ApplySharedPref")
 fun save(session:Session?) {
  if(session==null){prefs.edit().clear().commit();return}
  val cipher=Cipher.getInstance("AES/GCM/NoPadding").apply{init(Cipher.ENCRYPT_MODE,key())}
  prefs.edit().putString("iv",Base64.encodeToString(cipher.iv,Base64.NO_WRAP)).putString("value",Base64.encodeToString(cipher.doFinal(session.json().toString().toByteArray()),Base64.NO_WRAP)).commit()
 }
 fun load():Session? {
  val value=prefs.getString("value",null)?:return null
  return try {
   val cipher=Cipher.getInstance("AES/GCM/NoPadding").apply{init(Cipher.DECRYPT_MODE,key(),javax.crypto.spec.GCMParameterSpec(128,Base64.decode(prefs.getString("iv",""),Base64.NO_WRAP)))}
   Session.from(JSONObject(String(cipher.doFinal(Base64.decode(value,Base64.NO_WRAP)))))
  }catch(_:Throwable){save(null);null}
 }
}
class Api(val session:Session) {
 companion object {
  val client=OkHttpClient.Builder().followRedirects(false).followSslRedirects(false).connectTimeout(15,TimeUnit.SECONDS).readTimeout(90,TimeUnit.SECONDS).build()
  fun address(input:String):String {
   val uri=URI(input.trim())
   require(uri.scheme=="https" && !uri.host.isNullOrBlank() && uri.userInfo==null && uri.query==null && uri.fragment==null){"Enter an HTTPS server address"}
   return uri.toString().trimEnd('/')+"/"
  }
  fun login(address:String,name:String,password:String):Session {
   val api=Api(Session(address(address),"","",""))
   val result=api.json("api/v1/session","POST",JSONObject().put("username",name).put("password",password).put("remember",true))
   return Session(api.session.address,result.getJSONObject("user").getString("id"),result.getJSONObject("user").getString("username"),result.getString("token"))
  }
 }
 fun execute(path:String,method:String="GET",body:RequestBody?=null):Response {
  require(path.startsWith("api/v1/")&&!path.contains("..")&&!path.contains("\\")&&!path.contains("#")&&!path.contains("\r")&&!path.contains("\n"))
  val req=Request.Builder().url(session.address+path).method(method,body)
  if(session.token.isNotEmpty())req.header("Authorization","Bearer "+session.token)
  val response=client.newCall(req.build()).execute()
  if(!response.isSuccessful){val status=response.code;response.close();error(if(status==401)"Session expired. Sign in again." else "Server request failed ($status)")}
  return response
 }
 fun raw(path:String,method:String="GET",value:JSONObject?=null):String {
  val body=if(method in listOf("POST","PUT"))(value?:JSONObject()).toString().toRequestBody("application/json".toMediaType()) else null
  return execute(path,method,body).use{r->
   val source=r.body?.source()?:return@use ""
   require(!source.request(8L*1024*1024+1)){"Server response too large"}
   source.readUtf8()
  }
 }
 suspend fun rawCancellable(path:String,value:JSONObject):String{
  require(path.startsWith("api/v1/")&&!path.contains("..")&&!path.contains("\\")&&!path.contains("#")&&!path.contains("\r")&&!path.contains("\n"))
  val request=Request.Builder().url(session.address+path).header("Authorization","Bearer "+session.token).post(value.toString().toRequestBody("application/json".toMediaType())).build()
  return HttpAwait.body(client.newCall(request))
 }
 suspend fun jsonCancellable(path:String,value:JSONObject):JSONObject{
  val raw=rawCancellable(path,value)
  return kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default){JSONObject(raw)}
 }
 suspend fun bytesCancellable(path:String,limit:Long):ByteArray{
  require(path.startsWith("api/v1/")&&!path.contains("..")&&!path.contains("\\")&&!path.contains("#")&&!path.contains("\r")&&!path.contains("\n"))
  val request=Request.Builder().url(session.address+path).header("Authorization","Bearer "+session.token).build()
  return HttpAwait.bytes(client.newCall(request),limit)
 }
 fun json(path:String,method:String="GET",value:JSONObject?=null)=JSONObject(raw(path,method,value))
}
