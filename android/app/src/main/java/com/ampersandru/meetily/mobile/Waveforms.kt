package com.ampersandru.meetily.mobile
import java.io.File
import java.io.RandomAccessFile
import org.json.JSONArray
object Waveforms{
 fun local(file:File):List<Float>{
  if(!file.isFile||file.length()<44)return emptyList()
  return RandomAccessFile(file,"r").use{input->
   input.seek(44);val bytes=ByteArray(32000);val peaks=mutableListOf<Float>()
   while(input.filePointer<input.length()&&peaks.size<86400){
    val n=input.read(bytes);if(n<0)break
    var peak=0
    for(i in 0 until n/2){val sample=((bytes[i*2].toInt()and 255)or(bytes[i*2+1].toInt()shl 8)).toShort();peak=maxOf(peak,kotlin.math.abs(sample.toInt()))}
    peaks.add(peak/32768f)
   };peaks
  }
 }
 fun parse(raw:String):List<Float>{val rows=JSONArray(raw);require(rows.length()<=86400);return (0 until rows.length()).map{rows.getDouble(it).toFloat().also{v->require(v.isFinite()&&v in 0f..1f)}}}
 fun bars(peaks:List<Float>,count:Int=100):List<Float>{
  if(peaks.size<=count)return peaks
  return (0 until count).map{i->peaks.subList(i*peaks.size/count,((i+1)*peaks.size/count).coerceAtLeast(i*peaks.size/count+1)).maxOrNull()?:0f}
 }
}
