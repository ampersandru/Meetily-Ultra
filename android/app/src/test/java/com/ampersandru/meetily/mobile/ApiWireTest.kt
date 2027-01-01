package com.ampersandru.meetily.mobile

import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.*
import org.junit.Test

class ApiWireTest {
 @Test fun bearerTokenStaysOnTheChosenServerWhenRedirected(){
  MockWebServer().use{origin->MockWebServer().use{other->
   origin.start();other.start()
   origin.enqueue(MockResponse().setResponseCode(307).setHeader("Location",other.url("/collect")))
   val api=Api(Session(origin.url("/").toString(),"account","user","fixture-secret"))
   assertTrue(runCatching{api.raw("api/v1/me")}.isFailure)
   assertEquals("Bearer fixture-secret",origin.takeRequest().getHeader("Authorization"))
   assertEquals(0,other.requestCount)
  }}
 }
 @Test fun failureMessagesNeverIncludePrivateResponseBodies(){
  MockWebServer().use{origin->
   origin.start();origin.enqueue(MockResponse().setResponseCode(500).setBody("secret diagnostic"))
   val error=runCatching{Api(Session(origin.url("/").toString(),"u","user","token")).raw("api/v1/me")}.exceptionOrNull()
   assertEquals("Server request failed (500)",error?.message)
  }
 }
}
