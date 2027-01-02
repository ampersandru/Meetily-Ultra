package com.ampersandru.meetily.mobile
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
@Composable fun SearchControls(query:String,onQuery:(String)->Unit,label:String,onSearch:()->Unit,onAsk:()->Unit,asking:Boolean=false){
 Row(Modifier.fillMaxWidth(),horizontalArrangement=Arrangement.spacedBy(8.dp),verticalAlignment=androidx.compose.ui.Alignment.CenterVertically){
  OutlinedTextField(query,onQuery,modifier=Modifier.weight(1f),label={Text("Search or Ask AI")})
  Column(verticalArrangement=Arrangement.spacedBy(6.dp)){
   OutlinedButton(modifier=Modifier.width(124.dp).height(48.dp),shape=RoundedCornerShape(12.dp),enabled=query.isNotBlank(),onClick=onSearch){
    Icon(Icons.Outlined.Search,null,Modifier.size(18.dp));Spacer(Modifier.width(6.dp));Text("Search")
   }
   Button(modifier=Modifier.width(124.dp).height(48.dp),shape=RoundedCornerShape(12.dp),enabled=query.isNotBlank()&&!asking,onClick=onAsk){
    Icon(Icons.Outlined.AutoAwesome,null,Modifier.size(18.dp));Spacer(Modifier.width(6.dp));Text("Ask AI")
   }
  }
 }
}
