package com.ampersandru.meetily.mobile
object DiarizationPolicy {
 fun useBuffered(fast:Boolean,lagSeconds:Double)=fast&&lagSeconds.isFinite()&&lagSeconds>=8.0
}
