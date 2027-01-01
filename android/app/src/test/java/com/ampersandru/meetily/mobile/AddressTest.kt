package com.ampersandru.meetily.mobile
import org.junit.Test
import org.junit.Assert.*
class AddressTest {
 @Test fun serverUrlsCannotContainCredentialsOrRedirectFragments() {
  assertEquals("https://example.org/service/",Api.address("https://example.org/service"))
  for(url in listOf("http://example.org","https://user:secret@example.org","https://example.org/#token","https://example.org/?token=x","javascript:alert(1)")){
   assertTrue(runCatching{Api.address(url)}.isFailure)
  }
 }
 @Test fun wavHeaderIsConsistent(){
  val file=java.io.File.createTempFile("meetily",".wav")
  try{Wav.header(file,32000);val h=java.nio.ByteBuffer.wrap(file.readBytes()).order(java.nio.ByteOrder.LITTLE_ENDIAN)
   assertEquals(32036,h.getInt(4));assertEquals(16000,h.getInt(24));assertEquals(32000,h.getInt(40))
  }finally{file.delete()}
 }
}
