package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
class TurnAttributionTest {
 @Test fun explicitNamesSurviveAndNumberedChannelsStayAnonymous(){
  val turns=listOf(SpeakerTurn(0.0,4.0,1),SpeakerTurn(4.0,8.0,2))
  assertEquals("Speaker 1",TurnAttribution.label(0.0,3.0,"Microphone",turns))
  assertEquals("Speaker 2",TurnAttribution.label(5.0,7.0,"Device audio",turns))
  assertEquals("Alice",TurnAttribution.label(5.0,7.0,"Alice",turns))
  assertEquals("Microphone",TurnAttribution.label(9.0,10.0,"Microphone",turns))
 }
 @Test fun overlappingSpeechKeepsBothChannels(){
  assertEquals("Speaker 1 + Speaker 2",TurnAttribution.label(0.0,4.0,"Microphone",listOf(SpeakerTurn(0.0,4.0,1),SpeakerTurn(1.0,4.0,2))))
 }
}
