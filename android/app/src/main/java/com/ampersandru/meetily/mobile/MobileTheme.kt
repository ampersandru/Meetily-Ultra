package com.ampersandru.meetily.mobile
import androidx.compose.material3.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.sp
fun mobileColors(theme:String):ColorScheme{
 val light=theme=="vanilla"
 val bg=Color(if(light)0xFFEFE8DC else if(theme=="charcoal")0xFF141211 else 0xFF0A0C10)
 val panel=Color(if(light)0xFFFAF6EF else if(theme=="charcoal")0xFF1B1917 else 0xFF0F1218)
 val raised=Color(if(light)0xFFE8DFD0 else if(theme=="charcoal")0xFF262321 else 0xFF181D27)
 val ink=Color(if(light)0xFF2A2319 else if(theme=="charcoal")0xFFF0EDE9 else 0xFFE6EDF5)
 val accent=Color(if(light)0xFF2F5ECF else if(theme=="charcoal")0xFFDE8462 else if(theme=="deep-night")0xFF79ABF8 else 0xFF3B7CF0)
 return (if(light)lightColorScheme()else darkColorScheme()).copy(primary=accent,onPrimary=if(accent.luminance()>0.179)Color(0xFF111827)else Color.White,secondary=accent,background=bg,onBackground=ink,surface=panel,onSurface=ink,surfaceVariant=raised,onSurfaceVariant=ink,primaryContainer=raised,onPrimaryContainer=accent,secondaryContainer=raised,onSecondaryContainer=accent,tertiaryContainer=raised,surfaceContainer=panel,surfaceContainerHighest=raised,surfaceContainerHigh=raised,surfaceContainerLow=panel,surfaceContainerLowest=bg)
}

fun mobileTypography():Typography {
 val base=Typography()
 val family=androidx.compose.ui.text.font.FontFamily.SansSerif
 return base.copy(
  bodyLarge=base.bodyLarge.copy(fontFamily=family,fontSize=16.sp),
  bodyMedium=base.bodyMedium.copy(fontFamily=family),
  titleMedium=base.titleMedium.copy(fontFamily=family,fontWeight=androidx.compose.ui.text.font.FontWeight.SemiBold),
  titleLarge=base.titleLarge.copy(fontFamily=family,fontWeight=androidx.compose.ui.text.font.FontWeight.SemiBold),
  labelLarge=base.labelLarge.copy(fontFamily=family,fontWeight=androidx.compose.ui.text.font.FontWeight.Medium)
 )
}
