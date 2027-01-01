package com.ampersandru.meetily.mobile

data class TransferReceipt(val key:String,val size:Long,val sha256:String,val complete:Boolean)
object TransferChecks {
 fun verify(plans:List<TransferReceipt>,saved:List<TransferReceipt>){
  require(plans.isNotEmpty()&&plans.map{it.key}.distinct().size==plans.size){"Invalid upload manifest"}
  for(plan in plans){
   val matches=saved.filter{it.key==plan.key}
   require(matches.size==1){"Missing or duplicate transferred asset"}
   val asset=matches.single()
   require(asset.complete&&asset.size==plan.size&&asset.sha256==plan.sha256){"Transfer verification failed"}
  }
 }
}
