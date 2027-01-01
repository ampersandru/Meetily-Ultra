package com.ampersandru.meetily.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.AtomicFile
import org.json.*
import java.io.File
import java.util.UUID

object MeetingPhotos {
 val lock=Any()
 fun list(folder:File):JSONArray=synchronized(lock){
  val file=AtomicFile(File(folder,"photos.json"))
  if(!file.baseFile.exists()&&!File(folder,"photos.json.bak").exists())JSONArray()
  else file.openRead().bufferedReader().use{JSONArray(it.readText())}
 }
 fun add(context:Context,folder:File,uri:Uri,time:Double):JSONObject{
  require(time.isFinite()&&time>=0)
  val id=UUID.randomUUID().toString()
  val temp=File(folder,"$id.photo-part")
  val output=File(folder,"$id.jpg")
  try{
   require(folder.usableSpace>96L*1024*1024){"Not enough storage for photo"}
   context.contentResolver.openInputStream(uri)!!.use{input->temp.outputStream().use{out->
    val buf=ByteArray(65536);var total=0L
    while(true){val n=input.read(buf);if(n<0)break;total+=n;require(total<=64L*1024*1024){"Photo exceeds 64 MB"};out.write(buf,0,n)}
   }}
   val bounds=BitmapFactory.Options().apply{inJustDecodeBounds=true};BitmapFactory.decodeFile(temp.path,bounds)
   require(bounds.outWidth>0&&bounds.outHeight>0){"Unsupported photo"}
   var scale=1;while(maxOf(bounds.outWidth,bounds.outHeight)/scale>2048)scale*=2
   var bitmap=BitmapFactory.decodeFile(temp.path,BitmapFactory.Options().apply{inSampleSize=scale})?:error("Cannot decode photo")
   val orientation=runCatching{android.media.ExifInterface(temp.path).getAttributeInt(android.media.ExifInterface.TAG_ORIENTATION,1)}.getOrDefault(1)
   val matrix=android.graphics.Matrix().apply{when(orientation){2->setScale(-1f,1f);3->setRotate(180f);4->setScale(1f,-1f);5->{setRotate(90f);postScale(-1f,1f)};6->setRotate(90f);7->{setRotate(270f);postScale(-1f,1f)};8->setRotate(270f)}}
   if(!matrix.isIdentity){val rotated=Bitmap.createBitmap(bitmap,0,0,bitmap.width,bitmap.height,matrix,true);if(rotated!==bitmap){bitmap.recycle();bitmap=rotated}}
   try{java.io.FileOutputStream(output).use{out->check(bitmap.compress(Bitmap.CompressFormat.JPEG,88,out));out.fd.sync()}}finally{bitmap.recycle()}
   val row=JSONObject().put("key","photo-$id").put("name",output.name).put("kind","image").put("audio_time",time)
   synchronized(lock){
    require(!File(folder,"upload.json").exists()){"Transfer has started. Add photos before sending to server."}
    val rows=list(folder).put(row);val atomic=AtomicFile(File(folder,"photos.json"));val out=atomic.startWrite()
    try{out.write(rows.toString().toByteArray());atomic.finishWrite(out)}catch(t:Throwable){atomic.failWrite(out);throw t}
   }
   return row
  }catch(t:Throwable){output.delete();throw t}finally{temp.delete()}
 }
}
