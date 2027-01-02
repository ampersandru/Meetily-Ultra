package com.ampersandru.meetily.mobile
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject
@Composable fun SpeakerPicker(speaker:String,contacts:List<JSONObject>,busy:Boolean,onPick:(String,String?)->Unit,onCreate:(String)->Unit,onDismiss:()->Unit){
 var query by remember{mutableStateOf("")}
 AlertDialog(onDismissRequest=onDismiss,title={Text("Assign "+speaker)},text={
  Column(verticalArrangement=Arrangement.spacedBy(8.dp)){
   OutlinedTextField(query,{query=it},label={Text("Find or add a contact")})
   LazyColumn(Modifier.heightIn(max=300.dp)){
    items(contacts.filter{it.optString("display_name").contains(query,true)}){person->
     TextButton(enabled=!busy,onClick={onPick(person.optString("display_name"),person.optString("id"))}){Text(person.optString("display_name"))}
    }
   }
   if(query.isNotBlank())OutlinedButton(enabled=!busy,onClick={onCreate(query.trim())}){Text("Create contact “"+query.trim()+"”")}
  }
 },confirmButton={TextButton(onClick=onDismiss){Text("Cancel")}})
}
