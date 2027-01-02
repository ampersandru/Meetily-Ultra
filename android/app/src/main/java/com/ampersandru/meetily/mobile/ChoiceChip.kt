package com.ampersandru.meetily.mobile
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
@Composable fun ChoiceChip(selected:Boolean,onClick:()->Unit,label:@Composable ()->Unit){
 FilterChip(selected,onClick,label,shape=RoundedCornerShape(10.dp),
  leadingIcon=if(selected)({Icon(Icons.Outlined.Check,null)})else null,
  border=BorderStroke(if(selected)2.dp else 1.dp,if(selected)MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline),
  colors=FilterChipDefaults.filterChipColors(selectedContainerColor=MaterialTheme.colorScheme.primary,selectedLabelColor=MaterialTheme.colorScheme.onPrimary,selectedLeadingIconColor=MaterialTheme.colorScheme.onPrimary))
}
