package com.harshverma.ytvideodownloader.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.harshverma.ytvideodownloader.EngineState
import com.harshverma.ytvideodownloader.data.*
import com.harshverma.ytvideodownloader.ui.theme.*
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

private enum class NavTab(val label: String) {
    DOWNLOADS("Downloads"),
    PLAYLISTS("Playlists"),
    SETTINGS("Settings"),
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MainScreen(
    engineStateFlow: StateFlow<EngineState>,
    downloadManager: DownloadManager,
    incomingSharedUrl: String?,
    onConsumeSharedUrl: () -> Unit,
) {
    val engineState by engineStateFlow.collectAsState()
    val tasks by downloadManager.tasks.collectAsState()
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }

    var currentTab by remember { mutableStateOf(NavTab.DOWNLOADS) }
    var urlInput by remember { mutableStateOf("") }
    var selectedPreset by remember { mutableStateOf(FormatPreset.BEST) }
    var selectedQuality by remember { mutableStateOf(QualityOption.BEST) }
    var settings by remember { mutableStateOf(AppSettings()) }

    // Playlist state
    var playlistUrl by remember { mutableStateOf("") }
    var isFetchingPlaylist by remember { mutableStateOf(false) }
    var playlistResult by remember { mutableStateOf<PlaylistResult?>(null) }
    var playlistFilter by remember { mutableStateOf("") }
    var selectedPlaylistUrls by remember { mutableStateOf<Set<String>>(emptySet()) }

    LaunchedEffect(incomingSharedUrl) {
        if (!incomingSharedUrl.isNullOrBlank()) {
            urlInput = incomingSharedUrl
            currentTab = NavTab.DOWNLOADS
            onConsumeSharedUrl()
        }
    }

    val isReady = engineState is EngineState.Ready

    Scaffold(
        containerColor = BgObsidian,
        snackbarHost = { SnackbarHost(snackbarHostState) },
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Color(0xFF09090D)),
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Box(
                            modifier = Modifier
                                .size(32.dp)
                                .clip(RoundedCornerShape(9.dp))
                                .background(RosePrimary.copy(alpha = 0.16f)),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(Icons.Rounded.Download, contentDescription = null, tint = RosePrimary, modifier = Modifier.size(18.dp))
                        }
                        Column {
                            Text("YT Downloader", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = TextPrimary)
                            Text("v2.0.0 · Android", fontSize = 11.sp, color = TextMuted)
                        }
                    }
                },
                actions = {
                    val (dotColor, statusText) = when (engineState) {
                        is EngineState.Initializing -> IndigoAccent to "Syncing"
                        is EngineState.Ready -> EmeraldReady to "Ready"
                        is EngineState.Error -> AmberWarn to "Error"
                    }
                    Surface(
                        color = SurfaceDark,
                        shape = RoundedCornerShape(999.dp),
                        border = BorderStroke(1.dp, BorderSubtle),
                        modifier = Modifier.padding(end = 12.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                        ) {
                            Box(modifier = Modifier.size(7.dp).clip(CircleShape).background(dotColor))
                            Text(statusText, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = TextPrimary)
                        }
                    }
                },
            )
        },
        bottomBar = {
            NavigationBar(containerColor = Color(0xFF09090D)) {
                NavTab.entries.forEach { tab ->
                    val selected = currentTab == tab
                    NavigationBarItem(
                        selected = selected,
                        onClick = { currentTab = tab },
                        icon = {
                            val icon = when (tab) {
                                NavTab.DOWNLOADS -> Icons.Rounded.Download
                                NavTab.PLAYLISTS -> Icons.Rounded.PlaylistPlay
                                NavTab.SETTINGS -> Icons.Rounded.Settings
                            }
                            Icon(icon, contentDescription = tab.label)
                        },
                        label = { Text(tab.label, fontSize = 11.5.sp) },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = RosePrimary,
                            selectedTextColor = TextPrimary,
                            indicatorColor = RosePrimary.copy(alpha = 0.14f),
                            unselectedIconColor = TextMuted,
                            unselectedTextColor = TextMuted,
                        ),
                    )
                }
            }
        },
    ) { padding ->
        Box(modifier = Modifier.fillMaxSize().padding(padding)) {
            when (currentTab) {
                NavTab.DOWNLOADS -> DownloadsView(
                    urlInput = urlInput,
                    onUrlChange = { urlInput = it },
                    onPaste = {
                        clipboard.getText()?.text?.let { urlInput = it }
                    },
                    selectedPreset = selectedPreset,
                    onPresetChange = { selectedPreset = it },
                    selectedQuality = selectedQuality,
                    onQualityChange = { selectedQuality = it },
                    isReady = isReady,
                    tasks = tasks,
                    onStartDownload = {
                        val cleaned = downloadManager.cleanUrl(urlInput)
                        if (cleaned.isEmpty()) {
                            scope.launch { snackbarHostState.showSnackbar("Paste a video URL first") }
                            return@DownloadsView
                        }
                        if (downloadManager.isPlaylistUrl(cleaned) && !cleaned.contains("watch?")) {
                            playlistUrl = cleaned
                            urlInput = ""
                            currentTab = NavTab.PLAYLISTS
                            return@DownloadsView
                        }
                        downloadManager.enqueueAndStart(
                            url = cleaned,
                            title = null,
                            preset = selectedPreset,
                            quality = selectedQuality,
                            isSingleTab = true,
                            settings = settings,
                        )
                        urlInput = ""
                    },
                    onCancelTask = { downloadManager.cancel(it) },
                    onRetryTask = { downloadManager.retry(it, settings) },
                    onRemoveTask = { downloadManager.remove(it) },
                    onClearDone = { downloadManager.clearDone() },
                )

                NavTab.PLAYLISTS -> PlaylistsView(
                    playlistUrl = playlistUrl,
                    onUrlChange = { playlistUrl = it },
                    isFetching = isFetchingPlaylist,
                    isReady = isReady,
                    result = playlistResult,
                    filter = playlistFilter,
                    onFilterChange = { playlistFilter = it },
                    selectedUrls = selectedPlaylistUrls,
                    onToggleUrl = { url ->
                        selectedPlaylistUrls = if (url in selectedPlaylistUrls) {
                            selectedPlaylistUrls - url
                        } else {
                            selectedPlaylistUrls + url
                        }
                    },
                    onSelectAll = {
                        selectedPlaylistUrls = playlistResult?.entries?.map { it.url }?.toSet() ?: emptySet()
                    },
                    onDeselectAll = { selectedPlaylistUrls = emptySet() },
                    onFetch = {
                        if (!isReady || playlistUrl.isBlank()) return@PlaylistsView
                        isFetchingPlaylist = true
                        scope.launch {
                            val res = downloadManager.fetchPlaylist(playlistUrl)
                            isFetchingPlaylist = false
                            res.onSuccess { pl ->
                                playlistResult = pl
                                selectedPlaylistUrls = pl.entries.map { it.url }.toSet()
                            }.onFailure { err ->
                                snackbarHostState.showSnackbar("Playlist error: ${err.message}")
                            }
                        }
                    },
                    onDownloadSelected = {
                        val entries = playlistResult?.entries ?: return@PlaylistsView
                        var count = 0
                        entries.filter { it.url in selectedPlaylistUrls }.forEach { entry ->
                            downloadManager.enqueueAndStart(
                                url = entry.url,
                                title = entry.title,
                                preset = selectedPreset,
                                quality = selectedQuality,
                                isSingleTab = false,
                                settings = settings,
                            )
                            count++
                        }
                        if (count > 0) {
                            currentTab = NavTab.DOWNLOADS
                            scope.launch { snackbarHostState.showSnackbar("Started $count playlist video(s)") }
                        }
                    },
                )

                NavTab.SETTINGS -> SettingsView(
                    settings = settings,
                    onSettingsChange = { settings = it },
                    outputDir = downloadManager.getOutputDir().absolutePath,
                    isReady = isReady,
                    onUpdateYtDlp = {
                        scope.launch {
                            val res = downloadManager.updateYtDlp()
                            res.onSuccess { status ->
                                snackbarHostState.showSnackbar("yt-dlp: $status")
                            }.onFailure { err ->
                                snackbarHostState.showSnackbar("Update failed: ${err.message}")
                            }
                        }
                    },
                )
            }
        }
    }
}

@Composable
private fun DownloadsView(
    urlInput: String,
    onUrlChange: (String) -> Unit,
    onPaste: () -> Unit,
    selectedPreset: FormatPreset,
    onPresetChange: (FormatPreset) -> Unit,
    selectedQuality: QualityOption,
    onQualityChange: (QualityOption) -> Unit,
    isReady: Boolean,
    tasks: List<DownloadTask>,
    onStartDownload: () -> Unit,
    onCancelTask: (String) -> Unit,
    onRetryTask: (String) -> Unit,
    onRemoveTask: (String) -> Unit,
    onClearDone: () -> Unit,
) {
    var qualityExpanded by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // URL Input
        OutlinedTextField(
            value = urlInput,
            onValueChange = onUrlChange,
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            placeholder = { Text("Paste a video or playlist link...", color = TextMuted) },
            leadingIcon = { Icon(Icons.Rounded.Link, contentDescription = null, tint = TextMuted) },
            trailingIcon = {
                TextButton(onClick = onPaste) {
                    Text("Paste", color = IndigoAccent, fontSize = 12.sp)
                }
            },
            shape = RoundedCornerShape(12.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedContainerColor = SurfaceDark,
                unfocusedContainerColor = SurfaceDark,
                focusedBorderColor = RosePrimary,
                unfocusedBorderColor = BorderSubtle,
            ),
        )

        // Format + Quality + Download CTA
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            FormatPreset.entries.forEach { preset ->
                val active = selectedPreset == preset
                val bg by animateColorAsState(if (active) SurfaceElevated else SurfaceDark, label = "presetBg")
                Surface(
                    color = bg,
                    shape = RoundedCornerShape(8.dp),
                    border = BorderStroke(1.dp, if (active) RosePrimary.copy(alpha = 0.55f) else BorderSubtle),
                    modifier = Modifier.clickable { onPresetChange(preset) },
                ) {
                    Text(
                        text = preset.label,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = if (active) TextPrimary else TextMuted,
                        modifier = Modifier.padding(horizontal = 11.dp, vertical = 7.dp),
                    )
                }
            }

            Box {
                val isAudio = selectedPreset == FormatPreset.MP3
                Surface(
                    color = SurfaceDark,
                    shape = RoundedCornerShape(8.dp),
                    border = BorderStroke(1.dp, BorderSubtle),
                    modifier = Modifier.clickable(enabled = !isAudio) { qualityExpanded = true },
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                    ) {
                        Text(
                            text = if (isAudio) "Audio" else selectedQuality.label,
                            fontSize = 11.5.sp,
                            color = if (isAudio) TextMuted else TextPrimary,
                        )
                        Icon(Icons.Rounded.ArrowDropDown, contentDescription = null, tint = TextMuted, modifier = Modifier.size(16.dp))
                    }
                }
                DropdownMenu(
                    expanded = qualityExpanded,
                    onDismissRequest = { qualityExpanded = false },
                    containerColor = SurfaceElevated,
                ) {
                    QualityOption.entries.forEach { opt ->
                        DropdownMenuItem(
                            text = { Text(opt.label, color = if (opt == selectedQuality) RosePrimary else TextPrimary) },
                            onClick = {
                                onQualityChange(opt)
                                qualityExpanded = false
                            },
                        )
                    }
                }
            }

            Spacer(Modifier.weight(1f))

            Button(
                onClick = onStartDownload,
                enabled = isReady,
                colors = ButtonDefaults.buttonColors(containerColor = RosePrimary, contentColor = Color.White),
                shape = RoundedCornerShape(10.dp),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
            ) {
                Icon(Icons.Rounded.Download, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(5.dp))
                Text("Download", fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
            }
        }

        // Queue Header
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("Queue (${tasks.size})", fontSize = 14.sp, fontWeight = FontWeight.Bold, color = TextPrimary)
            if (tasks.any { it.status == DownloadStatus.FINISHED || it.status == DownloadStatus.ERROR || it.status == DownloadStatus.CANCELLED }) {
                TextButton(onClick = onClearDone) {
                    Text("Clear Done", fontSize = 12.sp, color = TextMuted)
                }
            }
        }

        // Queue List or Empty State
        if (tasks.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(RoundedCornerShape(14.dp))
                    .background(SurfaceDark.copy(alpha = 0.7f)),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(
                        modifier = Modifier
                            .size(54.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(RosePrimary.copy(alpha = 0.14f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Rounded.Download, contentDescription = null, tint = RosePrimary, modifier = Modifier.size(26.dp))
                    }
                    Text("No downloads yet", fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, color = TextPrimary)
                    Text("Paste a link above or Share from YouTube", fontSize = 12.sp, color = TextMuted)
                }
            }
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(tasks, key = { it.id }) { task ->
                    QueueTaskCard(
                        task = task,
                        onCancel = { onCancelTask(task.id) },
                        onRetry = { onRetryTask(task.id) },
                        onRemove = { onRemoveTask(task.id) },
                    )
                }
            }
        }
    }
}

@Composable
private fun QueueTaskCard(
    task: DownloadTask,
    onCancel: () -> Unit,
    onRetry: () -> Unit,
    onRemove: () -> Unit,
) {
    val isRunning = task.status == DownloadStatus.RESOLVING || task.status == DownloadStatus.DOWNLOADING
    val statusColor = when (task.status) {
        DownloadStatus.DOWNLOADING -> RosePrimary
        DownloadStatus.RESOLVING -> IndigoAccent
        DownloadStatus.FINISHED -> EmeraldReady
        DownloadStatus.ERROR -> Color(0xFFEF4444)
        DownloadStatus.CANCELLED -> AmberWarn
        DownloadStatus.QUEUED -> TextMuted
    }

    Surface(
        color = SurfaceDark,
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, BorderSubtle),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(
                    modifier = Modifier
                        .size(width = 70.dp, height = 40.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(BgObsidian),
                    contentAlignment = Alignment.Center,
                ) {
                    if (!task.thumbnailUrl.isNullOrBlank()) {
                        AsyncImage(
                            model = task.thumbnailUrl,
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = null, tint = TextMuted)
                    }
                }

                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = task.title,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = TextPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = "${task.preset.label} · ${task.quality.label} · ${task.status.name}",
                        fontSize = 11.sp,
                        color = statusColor,
                        maxLines = 1,
                    )
                }

                if (isRunning) {
                    IconButton(onClick = onCancel, modifier = Modifier.size(32.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Cancel", tint = RosePrimary, modifier = Modifier.size(18.dp))
                    }
                } else {
                    if (task.status == DownloadStatus.ERROR || task.status == DownloadStatus.CANCELLED) {
                        IconButton(onClick = onRetry, modifier = Modifier.size(32.dp)) {
                            Icon(Icons.Rounded.Refresh, contentDescription = "Retry", tint = IndigoAccent, modifier = Modifier.size(18.dp))
                        }
                    }
                    IconButton(onClick = onRemove, modifier = Modifier.size(32.dp)) {
                        Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove", tint = TextMuted, modifier = Modifier.size(18.dp))
                    }
                }
            }

            if (task.status == DownloadStatus.RESOLVING) {
                LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(99.dp)),
                    color = IndigoAccent,
                    trackColor = BgObsidian,
                )
            } else {
                LinearProgressIndicator(
                    progress = { task.progress },
                    modifier = Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(99.dp)),
                    color = if (task.status == DownloadStatus.FINISHED) EmeraldReady else RosePrimary,
                    trackColor = BgObsidian,
                )
            }

            Text(
                text = task.error ?: task.statusLine,
                fontSize = 11.sp,
                color = if (task.error != null) Color(0xFFF87171) else TextMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun PlaylistsView(
    playlistUrl: String,
    onUrlChange: (String) -> Unit,
    isFetching: Boolean,
    isReady: Boolean,
    result: PlaylistResult?,
    filter: String,
    onFilterChange: (String) -> Unit,
    selectedUrls: Set<String>,
    onToggleUrl: (String) -> Unit,
    onSelectAll: () -> Unit,
    onDeselectAll: () -> Unit,
    onFetch: () -> Unit,
    onDownloadSelected: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = playlistUrl,
                onValueChange = onUrlChange,
                modifier = Modifier.weight(1f),
                singleLine = true,
                placeholder = { Text("YouTube playlist URL...", color = TextMuted) },
                shape = RoundedCornerShape(12.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedContainerColor = SurfaceDark,
                    unfocusedContainerColor = SurfaceDark,
                    focusedBorderColor = RosePrimary,
                    unfocusedBorderColor = BorderSubtle,
                ),
            )
            Button(
                onClick = onFetch,
                enabled = isReady && !isFetching && playlistUrl.isNotBlank(),
                colors = ButtonDefaults.buttonColors(containerColor = RosePrimary, contentColor = Color.White),
                shape = RoundedCornerShape(10.dp),
            ) {
                Text(if (isFetching) "..." else "Fetch")
            }
        }

        if (result == null) {
            Box(
                modifier = Modifier.fillMaxSize().clip(RoundedCornerShape(14.dp)).background(SurfaceDark.copy(alpha = 0.7f)),
                contentAlignment = Alignment.Center,
            ) {
                Text("Paste a playlist link and tap Fetch", color = TextMuted, fontSize = 13.sp)
            }
        } else {
            val filtered = result.entries.filter { it.title.contains(filter, ignoreCase = true) }
            OutlinedTextField(
                value = filter,
                onValueChange = onFilterChange,
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                placeholder = { Text("Filter ${result.entries.size} videos...", color = TextMuted) },
                shape = RoundedCornerShape(10.dp),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = onSelectAll) { Text("All", color = TextPrimary) }
                TextButton(onClick = onDeselectAll) { Text("None", color = TextMuted) }
                Spacer(Modifier.weight(1f))
                Button(
                    onClick = onDownloadSelected,
                    enabled = selectedUrls.isNotEmpty() && isReady,
                    colors = ButtonDefaults.buttonColors(containerColor = RosePrimary, contentColor = Color.White),
                ) {
                    Text("Download (${selectedUrls.size})")
                }
            }
            LazyColumn(modifier = Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(filtered, key = { it.index }) { entry ->
                    val checked = entry.url in selectedUrls
                    Surface(
                        color = SurfaceDark,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, BorderSubtle),
                        modifier = Modifier.fillMaxWidth().clickable { onToggleUrl(entry.url) },
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                        ) {
                            Checkbox(checked = checked, onCheckedChange = { onToggleUrl(entry.url) })
                            Column(modifier = Modifier.weight(1f)) {
                                Text(entry.title, fontSize = 12.5.sp, color = TextPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("#${entry.index} · ${entry.duration}", fontSize = 11.sp, color = TextMuted)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsView(
    settings: AppSettings,
    onSettingsChange: (AppSettings) -> Unit,
    outputDir: String,
    isReady: Boolean,
    onUpdateYtDlp: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Settings", fontSize = 16.sp, fontWeight = FontWeight.Bold, color = TextPrimary)

        Surface(color = SurfaceDark, shape = RoundedCornerShape(12.dp), border = BorderStroke(1.dp, BorderSubtle)) {
            Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SettingToggle("Ignore Playlist on Single Links", settings.noPlaylistSingle) {
                    onSettingsChange(settings.copy(noPlaylistSingle = it))
                }
                SettingToggle("Embed Thumbnail", settings.embedThumbnail) {
                    onSettingsChange(settings.copy(embedThumbnail = it))
                }
                SettingToggle("Embed Chapters", settings.embedChapters) {
                    onSettingsChange(settings.copy(embedChapters = it))
                }
                SettingToggle("Skip Sponsors (SponsorBlock)", settings.sponsorBlock) {
                    onSettingsChange(settings.copy(sponsorBlock = it))
                }
            }
        }

        Button(
            onClick = onUpdateYtDlp,
            enabled = isReady,
            colors = ButtonDefaults.buttonColors(containerColor = SurfaceElevated, contentColor = TextPrimary),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Icon(Icons.Rounded.SystemUpdate, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text("Update yt-dlp Engine")
        }

        Text("Save folder: $outputDir", fontSize = 11.5.sp, color = TextMuted)
    }
}

@Composable
private fun SettingToggle(label: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().clickable { onCheckedChange(!checked) },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(label, fontSize = 13.sp, color = TextPrimary)
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}

