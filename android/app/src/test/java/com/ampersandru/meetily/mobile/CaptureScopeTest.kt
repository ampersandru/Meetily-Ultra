package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
class CaptureScopeTest {
 @Test fun onlyExplicitAllAudioCanHaveNoUidFilter(){
  assertNull(CaptureScope.matchingUid(null,null,null))
  assertEquals(12001,CaptureScope.matchingUid("meeting.app",12001,12001))
 }
 @Test fun missingOrReinstalledAppCannotExpandToAllAudio(){
  for((actual,expected) in listOf(null to 12001,12002 to 12001,12001 to null)){
   assertTrue(runCatching{CaptureScope.matchingUid("meeting.app",actual,expected)}.isFailure)
  }
 }
}
