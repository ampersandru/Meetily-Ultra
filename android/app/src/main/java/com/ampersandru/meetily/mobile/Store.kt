package com.ampersandru.meetily.mobile

import android.content.Context
import android.util.AtomicFile
import org.json.JSONObject
import org.json.JSONArray
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID

class Store(val context:Context) {
 companion object{private val journalLock=Any()}
 val root=File(context.filesDir,"meetings").apply{mkdirs()}
 fun create():File {
  val folder=File(root,UUID.randomUUID().toString()).apply{mkdir()}
  write(folder,JSONObject().put("id",folder.name).put("title","New meeting").put("created",java.time.Instant.now().toString()).put("state","recording").put("samples",0).put("transcripts",JSONArray()))
  return folder
 }
 fun read(folder:File)=synchronized(journalLock){AtomicFile(File(folder,"meeting.json")).openRead().bufferedReader().use{JSONObject(it.readText())}}
 fun update(folder:File,change:(JSONObject)->JSONObject)=synchronized(journalLock){val next=change(read(folder));write(folder,next);next}
 fun write(folder:File,data:JSONObject)=synchronized(journalLock) {
  val file=AtomicFile(File(folder,"meeting.json"))
  val output=file.startWrite()
  try {output.write(data.toString().toByteArray());file.finishWrite(output)}catch(t:Throwable){file.failWrite(output);throw t}
 }
 fun folders()=root.listFiles()?.filter{it.isDirectory&&(File(it,"meeting.json").isFile||File(it,"meeting.json.bak").isFile)}?.sortedByDescending{it.lastModified()}?:emptyList()
 fun recover() {
  for(folder in folders()){
   val data=read(folder)
   if(data.optString("state") in listOf("recording","finishing") && RecordingService.current.value.id!=folder.name){
    val audio=File(folder,"audio.wav")
    if(audio.length()>=44){Wav.header(audio,audio.length()-44);data.put("samples",(audio.length()-44)/2)}
    for(name in listOf("system.wav","microphone.wav"))File(folder,name).takeIf{it.length()>=44}?.let{Wav.header(it,it.length()-44)}
    data.put("state","interrupted");write(folder,data)
   }
  }
 }
 fun folder(id:String):File {require(UUID.fromString(id).toString()==id);return File(root,id)}
}
object Wav {
 fun header(file:File,bytes:Long) {
  require(bytes>=0 && bytes<=0xffffffffL-36)
  val h=ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN)
  h.put("RIFF".toByteArray()).putInt((bytes+36).toInt()).put("WAVEfmt ".toByteArray()).putInt(16).putShort(1).putShort(1)
   .putInt(16000).putInt(32000).putShort(2).putShort(16).put("data".toByteArray()).putInt(bytes.toInt())
  RandomAccessFile(file,"rw").use{it.write(h.array());it.fd.sync()}
 }
}
