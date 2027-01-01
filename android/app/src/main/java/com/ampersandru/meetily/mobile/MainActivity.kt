package com.ampersandru.meetily.mobile

import android.Manifest
import android.app.Activity
import android.content.*
import android.content.pm.PackageManager
import android.media.MediaPlayer
import android.media.projection.MediaProjectionManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.work.*
import kotlinx.coroutines.*
import org.json.*
import java.io.File
import java.net.URLEncoder
import java.util.concurrent.TimeUnit

class MainActivity:ComponentActivity() {
 private var startAfterPermission:(()->Unit)?=null
 private val permission=registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()){grants->
  if(grants[Manifest.permission.RECORD_AUDIO]==true)startAfterPermission?.invoke()
  startAfterPermission=null
 }
 private var wantsLive=false
 private var wantsEngine="tinyasr"
 private var language="en"
 private val projection=registerForActivityResult(ActivityResultContracts.StartActivityForResult()){r->
  if(r.resultCode==Activity.RESULT_OK && r.data!=null)startRecord(true,r.data)
 }
 private var player:MediaPlayer?=null
 private fun startRecord(playback:Boolean,grant:Intent?=null) {
  if(RecordingService.current.value.running)return
  val intent=Intent(this,RecordingService::class.java).putExtra("playback",playback).putExtra("transcribe",wantsLive).putExtra("language",language).putExtra("engine",wantsEngine)
  if(grant!=null)intent.putExtra("projection",grant)
  if(playback){
   val selected=getPreferences(0).getString("capture_package",null)
   if(selected!=null){
    val uid=getPreferences(0).getInt("capture_uid",-1)
    intent.putExtra("capture_package",selected).putExtra("capture_uid",uid).putExtra("capture_label",getPreferences(0).getString("capture_label",selected))
   }
  }
  ContextCompat.startForegroundService(this,intent)
 }
 private fun record(playback:Boolean) {
  val action={
   if(playback)projection.launch((getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager).createScreenCaptureIntent())
   else startRecord(false)
  }
  if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){
   startAfterPermission=action
   permission.launch(if(android.os.Build.VERSION.SDK_INT>=33)arrayOf(Manifest.permission.RECORD_AUDIO,Manifest.permission.POST_NOTIFICATIONS)else arrayOf(Manifest.permission.RECORD_AUDIO))
  }else action()
 }
 override fun onCreate(savedInstanceState:Bundle?) {
  super.onCreate(savedInstanceState)
  Store(this@MainActivity).recover()
  setContent{App()}
 }
 override fun onDestroy(){player?.release();super.onDestroy()}

 @OptIn(ExperimentalMaterial3Api::class)
 @Composable fun App() {
  var dark by remember{mutableStateOf(getPreferences(0).getBoolean("dark",false))}
  val colors=if(dark)darkColorScheme(primary=Color(0xFFFF987A),background=Color(0xFF10141B),surface=Color(0xFF191F29)) else lightColorScheme(primary=Color(0xFFC85F3F),background=Color(0xFFF8F5EF),surface=Color(0xFFEEE8DC))
  MaterialTheme(colorScheme=colors){
   val scope=rememberCoroutineScope()
   var session by remember{mutableStateOf(Vault(this@MainActivity).load())}
   var tab by remember{mutableStateOf("Meetings")}
   var remote by remember{mutableStateOf(session!=null)}
   var groupFilter by remember{mutableStateOf<String?>(null)}
   var nextPage by remember{mutableStateOf<String?>(null)}
   var message by remember{mutableStateOf("")}
   var busy by remember{mutableStateOf(false)}
   var items by remember{mutableStateOf<List<JSONObject>>(emptyList())}
   var detail by remember{mutableStateOf<JSONObject?>(null)}
   var localId by remember{mutableStateOf<String?>(null)}
   var refresh by remember{mutableIntStateOf(0)}
   var query by remember{mutableStateOf("")}
   var searchMode by remember{mutableStateOf("hybrid")}
   var live by remember{mutableStateOf(false)}
   var liveEngine by remember{mutableStateOf(getPreferences(0).getString("live_engine","tinyasr")!!)}
   var postEngine by remember{mutableStateOf(getPreferences(0).getString("post_engine","tinyasr")!!)}
   var lang by remember{mutableStateOf("en")}
   var playback by remember{mutableStateOf(false)}
   var sourceLabel by remember{mutableStateOf(getPreferences(0).getString("capture_label","All permitted audio")!!)}
   var appPicker by remember{mutableStateOf(false)}
   var availableApps by remember{mutableStateOf<List<android.content.pm.ResolveInfo>>(emptyList())}
   var appQuery by remember{mutableStateOf("")}
   LaunchedEffect(appPicker){
    if(appPicker)availableApps=withContext(Dispatchers.IO){
     packageManager.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER),0)
      .filter{it.activityInfo.packageName!=packageName}.distinctBy{it.activityInfo.applicationInfo.uid}
      .sortedBy{it.loadLabel(packageManager).toString().lowercase()}
    }
   }
   if(appPicker)AlertDialog(onDismissRequest={appPicker=false},title={Text("Audio source")},text={
    Column{
     OutlinedTextField(appQuery,{appQuery=it},label={Text("Find app")})
     TextButton(onClick={getPreferences(0).edit().remove("capture_package").remove("capture_uid").putString("capture_label","All permitted audio").apply();sourceLabel="All permitted audio";appPicker=false}){Text("All permitted audio")}
     LazyColumn(Modifier.heightIn(max=350.dp)){
      items(availableApps.filter{it.loadLabel(packageManager).toString().contains(appQuery,true)} ){app->
       val label=app.loadLabel(packageManager).toString()
       TextButton(onClick={
        val info=app.activityInfo.applicationInfo
        getPreferences(0).edit().putString("capture_package",info.packageName).putInt("capture_uid",info.uid).putString("capture_label",label).apply()
        sourceLabel=label
        appPicker=false
        if((packageManager.getPackagesForUid(info.uid)?.size?:0)>1)message="Android shares this app's audio identity with another package. Both packages can be captured."
       }){Text(label)}
      }
     }
    }
   },confirmButton={TextButton(onClick={appPicker=false}){Text("Done")}})
   var modelReady by remember{mutableStateOf(Models.ready(this@MainActivity))}
   val recording by RecordingService.current.collectAsState()
   val activity by WorkManager.getInstance(this).getWorkInfosByTagFlow("meetily").collectAsState(initial=emptyList())
   fun action(block:suspend ()->Unit){scope.launch{busy=true;message="";try{block()}catch(t:Throwable){message=t.message?:"Operation failed"}finally{busy=false}}}
   suspend fun load(){
    val owner=session
    if(remote && session!=null){
     val api=Api(session!!)
     val data=withContext(Dispatchers.IO){
      when(tab){
       "Meetings"->{val page=api.json("api/v1/meetings"+(groupFilter?.let{"?group="+URLEncoder.encode(it,"UTF-8")}?:""));nextPage=page.optString("next").takeIf{it.isNotBlank()&&it!="null"};page.getJSONArray("meetings")}
       "Groups"->JSONArray(api.raw("api/v1/groups"))
       "Contacts"->JSONArray(api.raw("api/v1/workspace/contacts"))
       "Search"->if(query.isBlank())JSONArray()else JSONArray(api.raw("api/v1/search","POST",JSONObject().put("query",query).put("mode",searchMode).put("includeUngrouped",true)))
       else->JSONArray()
      }
     }
     if(session==owner&&remote)items=(0 until data.length()).map{data.getJSONObject(it)}
    }else items=Store(this@MainActivity).folders().map{Store(this@MainActivity).read(it)}
   }
   LaunchedEffect(activity){
    localId?.let{id->if(!recording.running)detail=Store(this@MainActivity).read(Store(this@MainActivity).folder(id))}
   }
   LaunchedEffect(tab,remote,session,refresh,recording.running,groupFilter){items=emptyList();try{load()}catch(t:Throwable){message=t.message?:"Cannot load library"}}
   Scaffold(
    containerColor=MaterialTheme.colorScheme.background,
    topBar={TopAppBar(title={Column{Text("Meetily Ultra",fontSize=21.sp);Text(if(remote)session?.username?:"Server" else "On this phone",fontSize=12.sp)}},actions={
     TextButton(onClick={tab="Account";detail=null}){Text("Account")}
    })},
    bottomBar={NavigationBar{
     listOf("Meetings","Groups","Contacts","Search").forEach{label->NavigationBarItem(selected=tab==label,onClick={tab=label;detail=null;localId=null;groupFilter=null},icon={Text(when(label){"Meetings"->"▤";"Groups"->"▦";"Contacts"->"◉";else->"⌕"})},label={Text(label)})}
    }}
   ){padding->
    Column(Modifier.padding(padding).fillMaxSize().padding(horizontal=16.dp),verticalArrangement=Arrangement.spacedBy(10.dp)){
     if(message.isNotBlank())Card(Modifier.fillMaxWidth()){Text(message,Modifier.padding(12.dp));TextButton(onClick={message=""}){Text("Dismiss")}}
     val jobs=activity.filter{!it.state.isFinished}
     if(jobs.isNotEmpty())Text("Activity · "+jobs.size+" active · "+jobs.first().progress.getString("message").orEmpty(),fontSize=12.sp)
     if(recording.running || recording.message.startsWith("Finishing")){
      Card(Modifier.fillMaxWidth()){
       Column(Modifier.padding(14.dp),verticalArrangement=Arrangement.spacedBy(8.dp)){
        Row{Text("● Recording · "+formatTime(recording.seconds),Modifier.weight(1f));TextButton(onClick={startService(Intent(this@MainActivity,RecordingService::class.java).setAction(RecordingService.STOP))}){Text("Stop")}}
        LinearProgressIndicator(progress={recording.level.coerceIn(0f,1f)},modifier=Modifier.fillMaxWidth())
        Text(recording.message,fontSize=12.sp)
        OutlinedButton(onClick={startService(Intent(this@MainActivity,RecordingService::class.java).setAction(RecordingService.BOOKMARK))}){Text("Bookmark this moment")}
        LazyColumn(Modifier.heightIn(max=250.dp)){
         item{Text(recording.text)}
         item{Text(recording.partial,color=MaterialTheme.colorScheme.primary)}
        }
       }
      }
     }
     if(tab=="Account"){
      LazyColumn(verticalArrangement=Arrangement.spacedBy(12.dp)){
       item{Text("Account & settings",style=MaterialTheme.typography.headlineSmall)}
       item{Row{FilterChip(selected=!remote,onClick={remote=false;detail=null},label={Text("This phone")});Spacer(Modifier.width(10.dp));FilterChip(selected=remote,onClick={remote=true;detail=null},label={Text("Meetily Server")})}}
       item{Row{Text("Dark theme",Modifier.weight(1f));Switch(checked=dark,onCheckedChange={dark=it;getPreferences(0).edit().putBoolean("dark",it).apply()})}}
       item{Text("On-device transcription",style=MaterialTheme.typography.titleMedium)}
       item{Text("TinyASR gives streaming captions. Parakeet v3 and Cohere Nano process speech chunks after pauses. Nemotron can identify speakers in saved audio after transcription. It runs on the phone CPU.",fontSize=13.sp)}
       item{Text("Live engine");Row{listOf("tinyasr","parakeet","cohere").forEach{id->FilterChip(selected=liveEngine==id,onClick={liveEngine=id;lang="en";getPreferences(0).edit().putString("live_engine",id).apply()},label={Text(id)})}}}
       item{Text("Saved-audio engine");Row{listOf("tinyasr","parakeet","cohere").forEach{id->FilterChip(selected=postEngine==id,onClick={postEngine=id;lang="en";getPreferences(0).edit().putString("post_engine",id).apply()},label={Text(id)})}}}
       item{OutlinedTextField(lang,{lang=it.trim().lowercase()},label={Text("Language code (for TinyASR / Cohere)")},supportingText={Text("TinyASR en/ru/uk. Cohere en/fr/de/es/it/pt/el/nl/pl/ar/ja/ko/zh/vi. Parakeet detects its language.")})}
       items(listOf("parakeet","cohere","nemotron")){id->
        val ready=Models.ready(this@MainActivity,id)
        val modelJobs=activity.filter{it.tags.contains("model-"+id)&&!it.state.isFinished}
        OutlinedButton(enabled=!busy&&!recording.running&&modelJobs.isEmpty(),onClick={
         val task=OneTimeWorkRequestBuilder<ModelDownloadWorker>().addTag("meetily").addTag("model-"+id).setInputData(workDataOf("engine" to id))
          .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()).build()
         WorkManager.getInstance(this@MainActivity).enqueueUniqueWork("model-"+id,ExistingWorkPolicy.KEEP,task)
         message="Model download queued. Keep at least 1.5 GB of storage free."
        }){Text(if(ready)"Verify / download "+id else "Download "+id+if(id=="parakeet")" · 672 MB" else if(id=="cohere")" Nano · 528 MB" else " diarization · 109 MB")}
       }
       item{Button(enabled=!busy&&!recording.running,onClick={action{withContext(Dispatchers.IO){Models.download(this@MainActivity){text->runOnUiThread{message=text}}};modelReady=Models.ready(this@MainActivity)}}){Text(if(modelReady)"Verify / download TinyASR" else "Download TinyASR · 35 MB")}}
       if(session==null){
        item{Login(busy,onPassword={address,name,password->action{
         session=withContext(Dispatchers.IO){Api.login(address,name,password)};Vault(this@MainActivity).save(session);remote=true;message="Connected"
        }},onBrowser={address->action{session=withContext(Dispatchers.IO){BrowserLogin.signIn(this@MainActivity,address)};Vault(this@MainActivity).save(session);remote=true;message="Connected"}})}
       }else{
        item{Text("Signed in as "+session!!.username+"\n"+session!!.address)}
        item{Button(enabled=!busy&&!recording.running,onClick={action{
         try{withContext(Dispatchers.IO){Api(session!!).raw("api/v1/session","DELETE")}}finally{Vault(this@MainActivity).save(null);session=null;remote=false;items=emptyList();detail=null;message="Signed out"}
        }}){Text("Sign out")}}
       }
       item{Text("Local recordings stay on this phone after upload. Server copies are verified before showing success.",fontSize=13.sp)}
      }
     }else if(detail!=null){
      val selected=detail!!
      val folder=localId?.let{Store(this@MainActivity).folder(it)}
      val content=if(folder!=null)selected else selected.optJSONObject("content")?:JSONObject()
      LazyColumn(verticalArrangement=Arrangement.spacedBy(10.dp)){
       item{TextButton(onClick={detail=null;localId=null}){Text("‹ Back")};Text(selected.optString("title","Meeting"),style=MaterialTheme.typography.headlineSmall)}
       if(selected.has("_contact"))item{
        val contact=selected.getJSONObject("_contact")
        for(key in listOf("display_name","name","email","company","role","notes")){
         val value=contact.optString(key).takeIf{it.isNotBlank()&&it!="null"}
         if(value!=null)Text(key.replace('_',' ')+": "+value)
        }
       }
       if(!selected.has("_contact"))item{Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
        Button(enabled=!busy,onClick={action{
         val audio=if(folder!=null)File(folder,"audio.wav")else withContext(Dispatchers.IO){downloadAudio(Api(session!!),selected)}
         player?.release();player=MediaPlayer().apply{setDataSource(audio.path);setOnPreparedListener{it.start()};prepareAsync()}
        }}){Text("Play audio")}
        OutlinedButton(onClick={player?.pause()}){Text("Pause")}
       }}
       if(folder!=null){
        item{OutlinedTextField(value=selected.optString("title"),onValueChange={value->val next=JSONObject(selected.toString()).put("title",value);Store(this@MainActivity).write(folder,next);detail=next},label={Text("Meeting title")},modifier=Modifier.fillMaxWidth(),enabled=!File(folder,"upload.json").exists()&&jobs.isEmpty()&&!(recording.running&&recording.id==folder.name))}
        item{Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
         Button(enabled=!busy&&session!=null&&!selected.optBoolean("uploaded")&&!recording.running,onClick={action{
          val pinned=selected.optString("destination")
          val target=session!!.address+"|"+session!!.user
          require(pinned.isBlank()||pinned==target){"Sign into the original upload account"}
          Store(this@MainActivity).write(folder,JSONObject(selected.toString()).put("destination",target))
          UploadWorker.queue(this@MainActivity,folder.name);message="Upload queued";refresh++
         }}){Text(if(selected.optBoolean("uploaded"))"Verified on server" else "Send to server")}
        }}
        item{Text(selected.optString("upload_error",selected.optString("state")),fontSize=12.sp)}
       item{OutlinedButton(enabled=EngineModels.ready(this@MainActivity,"nemotron")&&!recording.running&&!selected.optBoolean("uploaded")&&!File(folder,"upload.json").exists()&&jobs.isEmpty(),onClick={
        val task=OneTimeWorkRequestBuilder<DiarizationWorker>().addTag("meetily").setInputData(workDataOf("id" to folder.name)).build()
        WorkManager.getInstance(this@MainActivity).enqueueUniqueWork("meeting-"+folder.name,ExistingWorkPolicy.KEEP,task)
        message="Speaker separation queued. Transcript text and timings are preserved."
       }){Text("Identify speakers · Nemotron")}}
        item{OutlinedButton(enabled=Models.ready(this@MainActivity,postEngine)&&!recording.running&&!selected.optBoolean("uploaded")&&!File(folder,"upload.json").exists(),onClick={
         val task=OneTimeWorkRequestBuilder<RefineWorker>().addTag("meetily").setInputData(workDataOf("id" to folder.name,"language" to lang,"engine" to postEngine)).build()
         WorkManager.getInstance(this@MainActivity).enqueueUniqueWork("meeting-"+folder.name,ExistingWorkPolicy.KEEP,task);message="Local transcription queued"
        }){Text("Transcribe saved audio · "+postEngine)}}
       }
       val rows=content.optJSONArray("transcripts")?:JSONArray()
       if(!selected.has("_contact"))item{Text("Transcript",style=MaterialTheme.typography.titleLarge)}
       items(rows.length()){i->val row=rows.getJSONObject(i);Card(Modifier.fillMaxWidth()){Column(Modifier.padding(12.dp)){Text(row.optString("speaker","Speaker")+" · "+formatTime(row.optDouble("audio_start_time")),color=MaterialTheme.colorScheme.primary,fontSize=12.sp);Text(row.optString("transcript",row.optString("text")))}}}
       val assets=selected.optJSONArray("assets")?:JSONArray()
       if(assets.length()>0)item{Text("Files",style=MaterialTheme.typography.titleLarge)}
       items(assets.length()){index->
        val asset=assets.getJSONObject(index)
        OutlinedButton(enabled=!busy&&asset.optBoolean("complete"),onClick={action{
         val file=withContext(Dispatchers.IO){downloadAsset(Api(session!!),asset)}
         val uri=androidx.core.content.FileProvider.getUriForFile(this@MainActivity,packageName+".files",file)
         val type=android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())?:"application/octet-stream"
         startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri,type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        }}){Text(asset.optString("name","Attachment"))}
       }
       val summary=content.opt("summary")
       if(summary!=null&&summary!=JSONObject.NULL)item{Text("Summary",style=MaterialTheme.typography.titleLarge);Text(summary.toString())}
      }
     }else{
      if(!recording.running){
       Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
        Button(modifier=Modifier.weight(1f),enabled=!busy&&(!live||Models.ready(this@MainActivity,liveEngine)),onClick={wantsLive=live;wantsEngine=liveEngine;language=lang;record(playback)}){Text("● New recording")}
        OutlinedButton(onClick={refresh++}){Text("Refresh")}
       }
       Row(verticalAlignment=androidx.compose.ui.Alignment.CenterVertically){Checkbox(checked=live,onCheckedChange={live=it},enabled=Models.ready(this@MainActivity,liveEngine));Text("Live transcript · "+liveEngine,fontSize=13.sp)}
       Row{FilterChip(selected=!playback,onClick={playback=false},label={Text("Microphone")});Spacer(Modifier.width(8.dp));FilterChip(selected=playback,onClick={playback=true},label={Text("App audio")})}
       if(playback){
        OutlinedButton(onClick={appPicker=true}){Text("Audio source · "+sourceLabel)}
        Text("The Android sharing prompt grants permission. The audio source above controls which app is recorded. Apps can still block capture.",fontSize=12.sp,color=MaterialTheme.colorScheme.primary)
       }
       if(live)Text("Engine · "+liveEngine+" · language "+if(liveEngine=="parakeet")"auto" else lang,fontSize=12.sp)
      }
      if(groupFilter!=null)TextButton(onClick={groupFilter=null}){Text("‹ All meetings")}
      if(remote&&session==null){Text("Connect to your server in Account.");TextButton(onClick={tab="Account"}){Text("Sign in")}}
      else{
       if(tab=="Search"&&remote){
       Row{OutlinedTextField(query,{query=it},modifier=Modifier.weight(1f),label={Text("Search server")});TextButton(onClick={refresh++}){Text("Search")}}
       Row{listOf("keyword","hybrid","semantic").forEach{mode->FilterChip(selected=searchMode==mode,onClick={searchMode=mode},label={Text(mode)})}}
       OutlinedButton(enabled=!busy&&query.isNotBlank(),onClick={action{
        message=withContext(Dispatchers.IO){Api(session!!).json("api/v1/ask","POST",JSONObject().put("question",query).put("mode",searchMode).put("includeUngrouped",true)).optString("answer","No answer returned")}
       }}){Text("Ask AI")}
      }

       if(!remote&&tab!="Meetings")Text("Groups, contacts and search are available when connected to your server.")
       else LazyColumn(verticalArrangement=Arrangement.spacedBy(8.dp)){
        if(items.isEmpty())item{Text(if(remote)"No results" else "Your recordings will appear here.",Modifier.padding(16.dp))}
        items(items){row->
         Card(Modifier.fillMaxWidth().clickable{
          action{
           if(!remote){localId=row.getString("id");detail=Store(this@MainActivity).read(Store(this@MainActivity).folder(localId!!))}
           else when(tab){
            "Meetings"->{localId=null;detail=withContext(Dispatchers.IO){Api(session!!).json("api/v1/meetings/"+row.getString("id"))}}
            "Search"->{val mid=row.optString("meetingId",row.optString("meeting_id"));if(mid.isNotEmpty()){detail=withContext(Dispatchers.IO){Api(session!!).json("api/v1/meetings/$mid")};localId=null}}
            "Groups"->{groupFilter=row.getString("id");tab="Meetings"}
            else->{detail=JSONObject().put("title",row.optJSONObject("data")?.optString("display_name","Contact")).put("_contact",row.optJSONObject("data"));localId=null}
           }
          }
         }){
          Column(Modifier.padding(16.dp)){
           Text(row.optString("title",row.optString("name",row.optString("meetingTitle",row.optString("display_name",row.optJSONObject("data")?.optString("display_name",row.optString("id"))?:row.optString("snippet",row.optString("id")))))),style=MaterialTheme.typography.titleMedium)
           Text(row.optString("created_at",row.optString("created",row.optString("snippet",""))).take(200),fontSize=12.sp)
          }
         }
        }
        if(remote&&tab=="Meetings"&&nextPage!=null)item{
         OutlinedButton(enabled=!busy,onClick={action{
          val owner=session
          val page=withContext(Dispatchers.IO){Api(owner!!).json("api/v1/meetings?after="+URLEncoder.encode(nextPage!!,"UTF-8")+(groupFilter?.let{"&group="+URLEncoder.encode(it,"UTF-8")}?:""))}
          if(session==owner){items=items+(0 until page.getJSONArray("meetings").length()).map{page.getJSONArray("meetings").getJSONObject(it)};nextPage=page.optString("next").takeIf{it.isNotBlank()&&it!="null"}}
         }}){Text("Load more meetings")}
        }
       }
      }
     }
    }
   }
  }
 }
 @Composable private fun Login(busy:Boolean,onPassword:(String,String,String)->Unit,onBrowser:(String)->Unit){
  var address by remember{mutableStateOf(getPreferences(0).getString("server","")?:"")}
  var username by remember{mutableStateOf("")};var password by remember{mutableStateOf("")}
  Column(verticalArrangement=Arrangement.spacedBy(10.dp)){
   OutlinedTextField(address,{address=it;getPreferences(0).edit().putString("server",it).apply()},label={Text("Server HTTPS address")},modifier=Modifier.fillMaxWidth())
   OutlinedTextField(username,{username=it},label={Text("Username")},modifier=Modifier.fillMaxWidth())
   OutlinedTextField(password,{password=it},label={Text("Password")},visualTransformation=androidx.compose.ui.text.input.PasswordVisualTransformation(),modifier=Modifier.fillMaxWidth())
   Button(enabled=!busy&&address.isNotBlank(),onClick={val p=password;password="";onPassword(address,username,p)}){Text("Sign in")}
   OutlinedButton(enabled=!busy&&address.isNotBlank(),onClick={onBrowser(address)}){Text("Sign in with browser")}
  }
 }
 private fun downloadAudio(api:Api,meeting:JSONObject):File{
  val assets=meeting.getJSONArray("assets")
  val asset=(0 until assets.length()).map{assets.getJSONObject(it)}.firstOrNull{it.getString("kind")=="audio"&&it.optBoolean("complete")}?:error("No playable audio")
  return downloadAsset(api,asset)
 }
 private fun downloadAsset(api:Api,asset:JSONObject):File{
  val id=asset.getString("id")
  require(java.util.UUID.fromString(id).toString()==id)
  val size=asset.getLong("size")
  require(size in 1..536870912L){"This alpha supports media downloads up to 512 MB"}
  val folder=File(cacheDir,"downloads").apply{mkdirs()}
  val target=File(folder,id+"."+asset.getString("name").substringAfterLast('.',"bin").filter{it.isLetterOrDigit()})
  val part=File(folder,id+".part")
  try{
   val digest=java.security.MessageDigest.getInstance("SHA-256")
   var bytes=0L
   api.execute("api/v1/assets/$id/content").use{r->r.body!!.byteStream().use{input->part.outputStream().use{output->
    val buf=ByteArray(65536)
    while(true){val n=input.read(buf);if(n<0)break;bytes+=n;require(bytes<=size);digest.update(buf,0,n);output.write(buf,0,n)}
   }}}
   require(bytes==size&&digest.digest().joinToString(""){"%02x".format(it)}==asset.getString("sha256")){"Downloaded file verification failed"}
   require(part.renameTo(target)){"Cannot save downloaded media"}
   return target
  }finally{part.delete()}
 }
 private fun formatTime(seconds:Double):String {val s=seconds.toLong().coerceAtLeast(0);return "%d:%02d".format(s/60,s%60)}
}
