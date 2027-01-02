package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.io.RandomAccessFile
class WavTailTest{
 @Test fun slowConsumerLosesNoSamplesOrTimeAfterLongBacklog(){
  val file=File.createTempFile("meetily-spool",".wav")
  try{
   val count=16000*20
   RandomAccessFile(file,"rw").use{out->out.write(ByteArray(44));repeat(count){i->val sample=(i%30000).toShort();out.write(sample.toInt()and 255);out.write(sample.toInt()shr 8)}}
   var consumed=0L
   while(consumed<count){val chunk=WavTail.read(file,consumed,count.toLong());assertTrue(chunk.size<=16000);chunk.forEachIndexed{i,value->assertEquals(((consumed+i)%30000).toFloat()/32768f,value,0f)};consumed+=chunk.size}
   assertEquals(count.toLong(),consumed);assertTrue(WavTail.read(file,consumed,consumed).isEmpty())
  }finally{file.delete()}
 }
 @Test fun neverReadsBeyondPublishedCapturePosition(){
  val file=File.createTempFile("meetily-spool",".wav")
  try{file.writeBytes(ByteArray(100));assertEquals(3,WavTail.read(file,0,3).size)}finally{file.delete()}
 }
}
