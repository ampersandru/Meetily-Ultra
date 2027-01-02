package com.ampersandru.meetily.mobile
import java.io.File
import java.io.RandomAccessFile
object WavTail {
 fun read(file:File,consumed:Long,published:Long):FloatArray{
  require(consumed>=0&&published>=consumed)
  val count=minOf(16000L,published-consumed).toInt()
  if(count==0)return FloatArray(0)
  val bytes=ByteArray(count*2)
  RandomAccessFile(file,"r").use{input->input.seek(44+consumed*2);input.readFully(bytes)}
  return FloatArray(count){i->((bytes[i*2].toInt()and 255)or(bytes[i*2+1].toInt()shl 8)).toShort()/32768f}
 }
}
