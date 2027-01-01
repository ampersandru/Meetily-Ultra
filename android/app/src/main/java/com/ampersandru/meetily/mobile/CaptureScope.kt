package com.ampersandru.meetily.mobile

/** Projection selects permission, while playback audio is explicitly restricted by UID. */
object CaptureScope {
 fun matchingUid(packageName:String?,resolvedUid:Int?,expectedUid:Int?):Int? {
  if(packageName==null)return null
  require(packageName.isNotBlank()){"Choose an audio source again"}
  require(resolvedUid!=null&&resolvedUid>=0&&resolvedUid==expectedUid){"Selected app changed or is unavailable. Choose it again."}
  return resolvedUid
 }
}
