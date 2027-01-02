package com.ampersandru.meetily.mobile
data class ActivityUpdate(val id:String,val state:String,val label:String,val message:String="")
class ActivityUpdates{
 private var previous=emptyMap<String,String>()
 fun observe(rows:List<ActivityUpdate>):String?{
  // Establish a baseline silently: old failures must not reappear after account/library changes.
  val completed=rows.lastOrNull{previous[it.id] in setOf("queued","running","blocked","enqueued","cancel_requested")&&it.state in setOf("done","failed","succeeded","cancelled","canceled")}
  previous=rows.take(1000).associate{it.id to it.state}
  return completed?.let{it.label+" · "+it.state+it.message.takeIf{m->m.isNotBlank()&&m!="null"}?.let{m->" · "+m}.orEmpty()}
 }
}
