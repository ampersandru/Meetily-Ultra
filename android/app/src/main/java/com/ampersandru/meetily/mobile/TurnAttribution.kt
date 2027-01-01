package com.ampersandru.meetily.mobile

data class SpeakerTurn(val start:Double,val end:Double,val speaker:Int)
object TurnAttribution {
 fun label(start:Double,end:Double,previous:String,turns:List<SpeakerTurn>):String{
  val generic=previous in listOf("Microphone","Device audio","Guest")||previous.matches(Regex("Speaker [1-8]( \\+ Speaker [1-8])*"))
  if(!generic||!start.isFinite()||!end.isFinite()||end<=start)return previous
  val overlap=turns.filter{it.speaker in 1..8&&it.start.isFinite()&&it.end.isFinite()&&it.end>it.start}
   .groupBy{it.speaker}.mapValues{(_,rows)->rows.sumOf{maxOf(0.0,minOf(end,it.end)-maxOf(start,it.start))}}
  val highest=overlap.values.maxOrNull()?:return previous
  if(highest<0.08)return previous
  return overlap.filterValues{it>=maxOf(0.08,highest*0.35)}.keys.sorted().joinToString(" + "){"Speaker $it"}
 }
}
