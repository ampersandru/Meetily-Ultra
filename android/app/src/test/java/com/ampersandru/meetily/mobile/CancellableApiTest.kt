package com.ampersandru.meetily.mobile
import kotlinx.coroutines.*
import okhttp3.mockwebserver.*
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.util.concurrent.TimeUnit
class CancellableApiTest{
 @Test fun stopCancelsTheActualHttpCallWithoutWaitingForReadTimeout()=runBlocking{
  MockWebServer().use{server->
   server.start();server.enqueue(MockResponse().setSocketPolicy(SocketPolicy.NO_RESPONSE))
   val api=Api(Session(server.url("/").toString(),"account","user","synthetic-token"))
   val work=launch{api.jsonCancellable("api/v1/ask",JSONObject().put("question","Synthetic question"))}
   assertNotNull(withContext(Dispatchers.IO){server.takeRequest(5,TimeUnit.SECONDS)})
   withTimeout(2000){work.cancelAndJoin()};assertTrue(work.isCancelled)
  }
 }
 @Test fun asyncFailuresDoNotExposePrivateResponseBodies()=runBlocking{
  MockWebServer().use{server->
   server.start();server.enqueue(MockResponse().setResponseCode(500).setBody("private diagnostic"))
   val result=runCatching{Api(Session(server.url("/").toString(),"a","user","token")).jsonCancellable("api/v1/ask",JSONObject())}
   assertEquals("Server request failed (500)",result.exceptionOrNull()?.message)
  }
 }
}
