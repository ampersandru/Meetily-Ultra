package com.ampersandru.meetily.mobile
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
@OptIn(ExperimentalLayoutApi::class)
@Composable fun SearchControls(query:String,onQuery:(String)->Unit,label:String,onSearch:()->Unit,onAsk:()->Unit,asking:Boolean=false,mode:String?=null,onMode:((String)->Unit)?=null,only:String?=null,types:Set<String>?=null,onTypes:((Set<String>)->Unit)?=null){
 val keyboard=LocalSoftwareKeyboardController.current
 var intent by remember(only){mutableStateOf(only?:"Search")}
 var expanded by remember{mutableStateOf(false)}
 fun submit(){if(query.isNotBlank()){keyboard?.hide();if(intent=="Ask AI"){if(!asking)onAsk()}else onSearch()}}
 OutlinedCard(Modifier.fillMaxWidth(),shape=RoundedCornerShape(16.dp)){
  Column(Modifier.padding(12.dp),verticalArrangement=Arrangement.spacedBy(10.dp)){
   TextField(query,onQuery,modifier=Modifier.fillMaxWidth(),singleLine=true,placeholder={Text(if(only==null)"Search or Ask AI"else only)},shape=RoundedCornerShape(12.dp),
    colors=TextFieldDefaults.colors(focusedIndicatorColor=Color.Transparent,unfocusedIndicatorColor=Color.Transparent),
    keyboardOptions=KeyboardOptions(imeAction=if(intent=="Ask AI")ImeAction.Send else ImeAction.Search),keyboardActions=KeyboardActions(onSearch={submit()},onSend={submit()},onDone={submit()}))
   Row(horizontalArrangement=Arrangement.spacedBy(8.dp)){
    if(only!="Ask AI")OutlinedButton(modifier=Modifier.weight(1f),shape=RoundedCornerShape(12.dp),enabled=query.isNotBlank(),onClick={intent="Search";submit()}){Icon(Icons.Outlined.Search,null);Spacer(Modifier.width(6.dp));Text("Search")}
    if(only!="Search")Button(modifier=Modifier.weight(1f),shape=RoundedCornerShape(12.dp),enabled=query.isNotBlank()&&!asking,onClick={intent="Ask AI";submit()}){Icon(Icons.Outlined.AutoAwesome,null);Spacer(Modifier.width(6.dp));Text("Ask AI")}
   }
   if(mode!=null&&onMode!=null)SectionSelector(listOf("keyword","hybrid","semantic"),mode,onMode)
   if(types!=null&&onTypes!=null){
    Row{TextButton(onClick={expanded=!expanded},modifier=Modifier.weight(1f)){Text("Search types · "+types.size+(if(expanded)" ▴"else " ▾"))};TextButton(onClick={onTypes(SearchKinds.all)}){Text("All")};TextButton(onClick={onTypes(emptySet())}){Text("None")}}
    if(expanded)FlowRow(horizontalArrangement=Arrangement.spacedBy(6.dp)){
     SearchKinds.labels.forEach{(key,title)->FilterChip(selected=key in types,onClick={onTypes(if(key in types)types-key else types+key)},label={Text(title)})}
    }
   }
  }
 }
}
@Composable fun LibrarySearch(query:String,onQuery:(String)->Unit,label:String){
 val keyboard=LocalSoftwareKeyboardController.current
 TextField(query,onQuery,modifier=Modifier.fillMaxWidth(),placeholder={Text(label)},singleLine=true,shape=RoundedCornerShape(14.dp),
  leadingIcon={Icon(Icons.Outlined.Search,null)},colors=TextFieldDefaults.colors(focusedIndicatorColor=Color.Transparent,unfocusedIndicatorColor=Color.Transparent),
  keyboardOptions=KeyboardOptions(imeAction=ImeAction.Search),keyboardActions=KeyboardActions(onSearch={keyboard?.hide()}))
}
