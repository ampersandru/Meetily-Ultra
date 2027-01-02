package com.ampersandru.meetily.mobile
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
class ServerRowsTest{
 @Test fun serverCamelCaseNamesAreNotReplacedByIds(){
  val row=JSONObject("""{"id":"opaque-id","revision":3,"data":{"displayName":"Tracy Smith","email":"tracy@example.test","notes":"Follow up"}}""")
  assertEquals("Tracy Smith",ServerRows.title(row))
  val contact=ServerRows.contact(row)
  assertEquals("Tracy Smith",contact.getString("display_name"));assertEquals("Follow up",contact.getString("notes"))
 }
 @Test fun ambiguousNamesDoNotLinkTheWrongPerson(){
  val person=JSONObject("""{"id":"p1","display_name":"Tracy"}""")
  val meeting=JSONObject("""{"overview":{"participants":[{"speaker":"Tracy","personId":"p2"}]}}""")
  assertFalse(ServerRows.participates(meeting,person,true))
  val named=JSONObject("""{"overview":{"participants":[{"speaker":"Tracy"}]}}""")
  assertFalse(ServerRows.participates(named,person,false));assertTrue(ServerRows.participates(named,person,true))
 }
}
