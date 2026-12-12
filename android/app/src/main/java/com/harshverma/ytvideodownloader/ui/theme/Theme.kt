package com.harshverma.ytvideodownloader.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

val BgObsidian = Color(0xFF0E0E13)
val SurfaceDark = Color(0xFF15151C)
val SurfaceElevated = Color(0xFF1C1C26)
val BorderSubtle = Color(0x14FFFFFF)
val RosePrimary = Color(0xFFF43F5E)
val IndigoAccent = Color(0xFF818CF8)
val EmeraldReady = Color(0xFF10B981)
val AmberWarn = Color(0xFFF59E0B)
val TextPrimary = Color(0xFFF4F4F7)
val TextMuted = Color(0xFF9D9EAD)

private val DarkScheme = darkColorScheme(
    primary = RosePrimary,
    onPrimary = Color.White,
    secondary = IndigoAccent,
    background = BgObsidian,
    surface = SurfaceDark,
    surfaceVariant = SurfaceElevated,
    onBackground = TextPrimary,
    onSurface = TextPrimary,
    onSurfaceVariant = TextMuted,
    outline = BorderSubtle,
)

@Composable
fun YtDownloaderTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkScheme,
        content = content,
    )
}

