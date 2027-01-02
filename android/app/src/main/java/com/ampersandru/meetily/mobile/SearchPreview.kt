package com.ampersandru.meetily.mobile
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import org.json.JSONObject
private object PreviewCache{
 val images=object:LruCache<String,Bitmap>(16*1024*1024){override fun sizeOf(key:String,value:Bitmap)=value.byteCount}
 val slots=Semaphore(2)
}
@Composable fun SearchPreview(row:JSONObject,session:Session){
 val path=SearchEvidence.previewPath(row)?:return
 val key=ServerSync.scope(session)+"|"+path+"|"+row.optString("audioStartTime")
 var bitmap by remember(key){mutableStateOf<Bitmap?>(null)}
 var error by remember(key){mutableStateOf("")}
 var retry by remember(key){mutableIntStateOf(0)}
 LaunchedEffect(key,retry){
  try{
   error="";bitmap=PreviewCache.images.get(key)
   if(bitmap==null)PreviewCache.slots.withPermit{
    val api=Api(session)
    val bytes=if(path.contains("/frames/")){
     val raw=api.bytesCancellable(path,4L*1024*1024)
     val value=withContext(Dispatchers.Default){JSONObject(raw.toString(Charsets.UTF_8))}
     val data=value.getString("dataUrl");require(data.startsWith("data:image/png;base64,")){"Unsupported frame preview"}
     withContext(Dispatchers.Default){Base64.decode(data.substringAfter(','),Base64.DEFAULT)}
    }else api.bytesCancellable(path,16L*1024*1024)
    val decoded=withContext(Dispatchers.Default){
     val bounds=BitmapFactory.Options().apply{inJustDecodeBounds=true};BitmapFactory.decodeByteArray(bytes,0,bytes.size,bounds)
     require(bounds.outWidth in 1..32768&&bounds.outHeight in 1..32768){"Preview format unavailable"}
     var sample=1;while(maxOf(bounds.outWidth,bounds.outHeight)/sample>640)sample*=2
     BitmapFactory.decodeByteArray(bytes,0,bytes.size,BitmapFactory.Options().apply{inSampleSize=sample})?:throw IllegalStateException("Preview unavailable")
    }
    ensureActive();PreviewCache.images.put(key,decoded);bitmap=decoded
   }
  }catch(t:CancellationException){throw t}catch(_:Throwable){error="Preview unavailable"}
 }
 if(bitmap!=null)Image(bitmap!!.asImageBitmap(),if(row.optString("sourceType")=="video")"Video snapshot"else "Image search result",Modifier.fillMaxWidth().heightIn(max=200.dp),contentScale=ContentScale.Fit)
 else if(error.isBlank())LinearProgressIndicator(Modifier.fillMaxWidth())
 else Row{Text(error,Modifier.weight(1f),style=MaterialTheme.typography.labelSmall);TextButton(onClick={retry++}){Text("Retry")}}
}
