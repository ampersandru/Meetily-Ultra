package com.ampersandru.meetily.mobile

import android.content.Context
import android.content.Intent
import android.net.Uri
import java.net.ServerSocket
import java.net.InetAddress
import java.security.MessageDigest
import java.util.UUID
import org.json.JSONObject

object BrowserLogin {
 fun signIn(context:Context,input:String):Session {
  val address=Api.address(input)
  val api=Api(Session(address,"","",""))
  require(api.raw("api/v1/oauth/status")=="true"){"Single sign-on is not configured on this server"}
  val verifier=UUID.randomUUID().toString().replace("-","")+UUID.randomUUID().toString().replace("-","")
  val challenge=MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()).joinToString(""){"%02x".format(it)}
  ServerSocket(0,1,InetAddress.getByName("127.0.0.1")).use{listener->
   listener.soTimeout=300_000
   context.startActivity(Intent(Intent.ACTION_VIEW,Uri.parse(address+"api/v1/oauth/start?port="+listener.localPort+"&challenge="+challenge)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
   val deadline=System.currentTimeMillis()+300_000
   while(System.currentTimeMillis()<deadline){
    listener.accept().use{socket->
     socket.soTimeout=2000
     val request=try{socket.getInputStream().bufferedReader().readLine().orEmpty()}catch(_:Exception){""}
     val prefix="GET /meetily/$challenge/"
     if(request.startsWith(prefix)&&request.endsWith(" HTTP/1.1")){
      val ticket=request.removePrefix(prefix).removeSuffix(" HTTP/1.1")
      if(ticket.length==43&&ticket.all{it.isLetterOrDigit()||it=='_'||it=='-'}){
       socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Meetily Ultra. You can close this tab.".toByteArray())
       val result=api.json("api/v1/oauth/exchange","POST",JSONObject().put("ticket",ticket).put("verifier",verifier).put("remember",true))
       return Session(address,result.getJSONObject("user").getString("id"),result.getJSONObject("user").getString("username"),result.getString("token"))
      }
     }
    }
   }
  }
  error("Browser sign-in timed out. Try again.")
 }
}
