package com.ampersandru.meetily.mobile
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.work.*
import java.io.File
import kotlinx.coroutines.*
object Transfers{
 private fun prefs(context:Context)=context.getSharedPreferences("automatic-transfers",0)
 fun deleteAudio(context:Context)=prefs(context).getBoolean("delete_audio",false)
 fun deleteAttachments(context:Context)=prefs(context).getBoolean("delete_attachments",false)
 fun enabled(context:Context)=prefs(context).getBoolean("enabled",false)
 fun wifi(context:Context)=prefs(context).getBoolean("wifi",true)
 fun connectedWifi(context:Context):Boolean{
  val manager=context.getSystemService(ConnectivityManager::class.java)
  return manager.getNetworkCapabilities(manager.activeNetwork)?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)==true
 }
 fun constraints(context:Context,automatic:Boolean)=Constraints.Builder().setRequiredNetworkType(if(automatic&&wifi(context))NetworkType.UNMETERED else NetworkType.CONNECTED)
  .setRequiresCharging(automatic&&prefs(context).getBoolean("charging",false))
  .setRequiresBatteryNotLow(automatic&&prefs(context).getBoolean("battery",true)).build()
 fun afterProcessing(context:Context,id:String){
  if(!enabled(context))return
  val session=Vault(context).load()?:return
  val store=Store(context);val folder=store.folder(id);val data=store.read(folder)
  if(data.optString("state")!="saved"||data.optBoolean("uploaded"))return
  val bound=data.optString("destination");if(bound.isNotBlank()&&bound!=ServerSync.scope(session))return
  store.update(folder){it.put("destination",ServerSync.scope(session))}
  val requests=mutableListOf<OneTimeWorkRequest>()
  if(!data.optBoolean("transcription_complete")&&data.optString("post_target","phone")=="phone"){
   val model=data.optString("post_engine","tinyasr")
   if(!Models.ready(context,model)){store.update(folder){it.put("upload_error","Download the selected post-call model before automatic transfer")};return}
   requests.add(OneTimeWorkRequestBuilder<RefineWorker>().addTag("meetily").setInputData(workDataOf("id" to id,"engine" to model,"language" to data.optString("language","en"))).build())
  }
  requests.add(OneTimeWorkRequestBuilder<UploadWorker>().addTag("meetily").setInputData(workDataOf("id" to id,"automatic" to true)).setConstraints(constraints(context,true)).build())
  WorkManager.getInstance(context).beginUniqueWork("meeting-"+id,ExistingWorkPolicy.KEEP,requests.first()).also{chain->
   var next=chain;for(work in requests.drop(1))next=next.then(work);next.enqueue()
  }
 }
 @Composable fun Settings(context:Context){
  val prefs=remember{prefs(context)}
  val scope=rememberCoroutineScope()
  var cleanupBusy by remember{mutableStateOf(false)}
  Column(verticalArrangement=Arrangement.spacedBy(8.dp)){
   Text("Automatic server transfers",style=MaterialTheme.typography.titleLarge)
   Text("Send completed phone meetings to the signed-in server after phone post-processing. Media remains on the phone unless you enable verified cleanup below. Manual Send now is independent of these conditions.")
   for((key,label,default)in listOf(Triple("enabled","Automatically send after processing",false),Triple("wifi","Only over Wi-Fi (unmetered)",true),Triple("charging","Only while charging",false),Triple("battery","Wait when battery is low",true))){
    var checked by remember(key){mutableStateOf(prefs.getBoolean(key,default))}
    Row{Text(label,Modifier.weight(1f));Switch(checked,{checked=it;prefs.edit().putBoolean(key,it).apply()})}
   }
   HorizontalDivider()
   Text("Verified local cleanup",style=MaterialTheme.typography.titleMedium)
   Text("After every uploaded asset is verified, remove only the selected local media. Transcripts and transfer receipts remain. Server copies are not deleted.")
   for((key,label)in listOf("delete_audio" to "Delete local audio after verified upload","delete_attachments" to "Delete local attachments after verified upload")){
    var checked by remember(key){mutableStateOf(prefs.getBoolean(key,false))}
    Row{Text(label,Modifier.weight(1f));Switch(checked,{checked=it;prefs.edit().putBoolean(key,it).apply()})}
   }
   var cleanupMessage by remember{mutableStateOf("")}
   OutlinedButton(enabled=!cleanupBusy,onClick={scope.launch{
    cleanupBusy=true
    try{
    val session=Vault(context).load()
    if(session==null||!deleteAudio(context)&&!deleteAttachments(context))cleanupMessage="Sign in and select which media to remove first"
    else{
     val count=withContext(Dispatchers.IO){
      var count=0;val store=Store(context)
      for(folder in store.folders()){val data=store.read(folder);if(data.optBoolean("uploaded")&&data.optString("destination")==ServerSync.scope(session)){CleanupWorker.queue(context,folder.name,deleteAudio(context),deleteAttachments(context));count++}}
      count
     }
     cleanupMessage="Queued verification for "+count+" meetings"
    }
    }catch(t:Throwable){cleanupMessage=t.message?:"Cleanup could not be queued"}finally{cleanupBusy=false}
   }}){Text("Clean up already uploaded media")}
   if(cleanupMessage.isNotBlank())Text(cleanupMessage)
  }
 }
}
