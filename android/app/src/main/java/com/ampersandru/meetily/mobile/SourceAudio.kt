package com.ampersandru.meetily.mobile
import org.json.*
import kotlin.math.sqrt
object SourceAudio {
 fun peak(pcm:ShortArray,count:Int):Int{var peak=0;for(i in 0 until count)peak=maxOf(peak,kotlin.math.abs(pcm[i].toInt()));return peak}
 fun bytes(pcm:ShortArray,count:Int):ByteArray=ByteArray(count*2).also{out->for(i in 0 until count){out[i*2]=(pcm[i].toInt()and 255).toByte();out[i*2+1]=(pcm[i].toInt()shr 8).toByte()}}
 fun mix(system:ShortArray,microphone:ShortArray,count:Int,micCount:Int):ShortArray{
  require(count in 0..system.size&&micCount in 0..minOf(count,microphone.size))
  return ShortArray(count){i->if(i<micCount)((system[i].toInt()+microphone[i].toInt())/2).toShort()else system[i]}
 }
 fun energy(pcm:ShortArray,count:Int):Double=if(count==0)0.0 else sqrt((0 until count).sumOf{val v=pcm[it]/32768.0;v*v}/count)
 fun role(system:Double,microphone:Double):String=when{
  microphone>=0.008&&system<0.008->"microphone"
  system>=0.008&&microphone<0.008->"system"
  system>=0.008&&microphone>=0.008->"mixed"
  else->"silence"
 }
 fun source(rows:JSONArray,start:Double,end:Double):String{
  if(!start.isFinite()||!end.isFinite()||end<=start)return "mixed"
  // Capture owns sorted, non-overlapping intervals. Binary search keeps a late
  // transcript lookup from scanning hours of history while capture waits to append.
  var low=0;var high=rows.length()
  while(low<high){val mid=(low+high)/2;val row=rows.optJSONObject(mid)?:return "mixed";if(row.optDouble("end",Double.POSITIVE_INFINITY)<=start)low=mid+1 else high=mid}
  var role:String?=null
  for(i in low until rows.length()){
   val row=rows.optJSONObject(i)?:return "mixed";if(row.optDouble("start")>=end)break
   val candidate=row.optString("source","mixed");if(candidate=="silence")continue
   if(role!=null&&role!=candidate)return "mixed";role=candidate
  }
  return role?:"mixed"
 }
}
class SourceTimeline {
 private val rows=JSONArray()
 @Synchronized fun add(start:Double,end:Double,role:String){
  val last=rows.optJSONObject(rows.length()-1)
  if(last!=null&&last.optString("source")==role)last.put("end",end)
  else if(rows.length()<144000)rows.put(JSONObject().put("start",start).put("end",end).put("source",role))
 }
 @Synchronized fun source(start:Double,end:Double)=SourceAudio.source(rows,start,end)
 @Synchronized fun snapshot()=JSONArray(rows.toString())
}
