package com.ampersandru.meetily.mobile
import org.junit.Assert.*
import org.junit.Test
class TransferChecksTest {
 private val audio=TransferReceipt("audio",100,"audio-hash",true)
 private val photo=TransferReceipt("photo-1",50,"photo-hash",true)
 @Test fun everyAssetIsVerifiedByKeyRegardlessOfServerOrdering(){
  TransferChecks.verify(listOf(audio,photo),listOf(photo,audio))
 }
 @Test fun anAudioSuccessCannotHideAnIncompleteOrCorruptPhoto(){
  for(bad in listOf(photo.copy(complete=false),photo.copy(size=49),photo.copy(sha256="wrong"))){
   assertTrue(runCatching{TransferChecks.verify(listOf(audio,photo),listOf(audio,bad))}.isFailure)
  }
 }
 @Test fun missingAndDuplicateAssetsCannotPass(){
  for(saved in listOf(listOf(audio),listOf(audio,photo,photo))){
   assertTrue(runCatching{TransferChecks.verify(listOf(audio,photo),saved)}.isFailure)
  }
 }
}
