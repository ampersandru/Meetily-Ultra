package com.ampersandru.meetily.mobile

/** Projection selects permission, while playback audio is explicitly restricted by UID. */
object CaptureScope {
 fun matchingUids(packages:List<String>,resolved:List<Int?>,expected:List<Int>):List<Int>{
  require(packages.size<=32&&packages.size==resolved.size&&packages.size==expected.size){"Choose audio sources again"}
  require(packages.distinct().size==packages.size){"Duplicate audio sources"}
  return packages.indices.map{matchingUid(packages[it],resolved[it],expected[it])!!}.distinct()
 }
 fun matchingUid(packageName:String?,resolvedUid:Int?,expectedUid:Int?):Int? {
  if(packageName==null)return null
  require(packageName.isNotBlank()){"Choose an audio source again"}
  require(resolvedUid!=null&&resolvedUid>=0&&resolvedUid==expectedUid){"Selected app changed or is unavailable. Choose it again."}
  return resolvedUid
 }
}
