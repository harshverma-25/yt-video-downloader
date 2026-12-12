package com.harshverma.ytvideodownloader.data

import android.content.Context
import android.media.MediaScannerConnection
import android.os.Environment
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.UUID

class DownloadManager(private val context: Context) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val _tasks = MutableStateFlow<List<DownloadTask>>(emptyList())
    val tasks: StateFlow<List<DownloadTask>> = _tasks.asStateFlow()

    fun getOutputDir(): File {
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val dir = File(downloads, "YTDownloader")
        if (!dir.exists()) dir.mkdirs()
        return dir
    }

    fun cleanUrl(raw: String): String {
        val trimmed = raw.trim().trim('\'', '"', '`')
        if (trimmed.isEmpty()) return ""
        val regex = Regex("""https?://[^\s'"`<>]+""")
        val match = regex.find(trimmed)
        return match?.value?.trimEnd(')', ']', '}', '>', '.', ',', ';', '\'', '"') ?: trimmed
    }

    fun isPlaylistUrl(url: String): Boolean {
        val lower = url.lowercase()
        return lower.contains("list=") || lower.contains("/playlist")
    }

    fun enqueueAndStart(
        url: String,
        title: String?,
        preset: FormatPreset,
        quality: QualityOption,
        isSingleTab: Boolean,
        settings: AppSettings,
    ) {
        val cleaned = cleanUrl(url)
        if (cleaned.isEmpty()) return

        val taskId = UUID.randomUUID().toString()
        val task = DownloadTask(
            id = taskId,
            url = cleaned,
            title = title?.takeIf { it.isNotBlank() } ?: cleaned,
            preset = preset,
            quality = quality,
            isSingleTab = isSingleTab,
            status = DownloadStatus.RESOLVING,
            statusLine = "Connecting...",
        )

        _tasks.update { listOf(task) + it }

        // Fetch YouTube oEmbed thumbnail & title in parallel
        scope.launch {
            fetchOEmbedMeta(cleaned)?.let { (metaTitle, thumb) ->
                updateTask(taskId) { current ->
                    current.copy(
                        title = if (current.title == current.url) metaTitle else current.title,
                        thumbnailUrl = thumb,
                    )
                }
            }
        }

        // Run yt-dlp download
        scope.launch {
            runDownload(task, settings)
        }
    }

    fun retry(taskId: String, settings: AppSettings) {
        val existing = _tasks.value.find { it.id == taskId } ?: return
        updateTask(taskId) {
            it.copy(
                status = DownloadStatus.RESOLVING,
                progress = 0f,
                etaSeconds = -1L,
                statusLine = "Retrying...",
                error = null,
            )
        }
        scope.launch {
            runDownload(existing, settings)
        }
    }

    fun cancel(taskId: String) {
        YoutubeDL.getInstance().destroyProcessById(taskId)
        updateTask(taskId) {
            it.copy(
                status = DownloadStatus.CANCELLED,
                statusLine = "Cancelled",
            )
        }
    }

    fun remove(taskId: String) {
        _tasks.update { list -> list.filterNot { it.id == taskId } }
    }

    fun clearDone() {
        _tasks.update { list ->
            list.filterNot {
                it.status == DownloadStatus.FINISHED ||
                    it.status == DownloadStatus.ERROR ||
                    it.status == DownloadStatus.CANCELLED
            }
        }
    }

    private fun runDownload(task: DownloadTask, settings: AppSettings) {
        val outDir = getOutputDir()
        val request = YoutubeDLRequest(task.url).apply {
            addOption("-o", "${outDir.absolutePath}/%(title)s.%(ext)s")
            addOption("-N", "8")
            addOption("--continue")
            addOption("--no-mtime")
            addOption("--socket-timeout", "15")

            if (task.isSingleTab && settings.noPlaylistSingle) {
                addOption("--no-playlist")
            }

            // Preset arguments
            val args = task.preset.args
            var i = 0
            while (i < args.size) {
                val flag = args[i]
                if (i + 1 < args.size && !args[i + 1].startsWith("-")) {
                    addOption(flag, args[i + 1])
                    i += 2
                } else {
                    addOption(flag)
                    i += 1
                }
            }

            if (task.preset != FormatPreset.MP3 && task.quality.height != null) {
                addOption("-S", "res:${task.quality.height}")
            }

            if (settings.embedThumbnail) addOption("--embed-thumbnail")
            if (settings.embedChapters) addOption("--embed-chapters")
            if (settings.sponsorBlock) addOption("--sponsorblock-remove", "default")
        }

        try {
            YoutubeDL.getInstance().execute(request, task.id) { progress, etaInSeconds, line ->
                val current = _tasks.value.find { it.id == task.id }
                if (current?.status == DownloadStatus.CANCELLED) return@execute

                val normalized = (progress / 100f).coerceIn(0f, 1f)
                updateTask(task.id) { t ->
                    t.copy(
                        status = DownloadStatus.DOWNLOADING,
                        progress = if (progress >= 0f) normalized else t.progress,
                        etaSeconds = etaInSeconds,
                        statusLine = line.take(80).ifBlank { "Downloading..." },
                    )
                }
            }

            val latest = _tasks.value.find { it.id == task.id }
            if (latest?.status != DownloadStatus.CANCELLED) {
                updateTask(task.id) {
                    it.copy(
                        status = DownloadStatus.FINISHED,
                        progress = 1f,
                        etaSeconds = 0L,
                        statusLine = "Saved to Downloads/YTDownloader",
                    )
                }
                MediaScannerConnection.scanFile(
                    context,
                    arrayOf(outDir.absolutePath),
                    null,
                    null,
                )
            }
        } catch (e: Exception) {
            val latest = _tasks.value.find { it.id == task.id }
            if (latest?.status != DownloadStatus.CANCELLED) {
                updateTask(task.id) {
                    it.copy(
                        status = DownloadStatus.ERROR,
                        statusLine = "Failed",
                        error = e.message ?: "Download failed",
                    )
                }
            }
        }
    }

    suspend fun fetchPlaylist(rawUrl: String): Result<PlaylistResult> = withContext(Dispatchers.IO) {
        val url = cleanUrl(rawUrl)
        if (url.isEmpty()) return@withContext Result.failure(IllegalArgumentException("Invalid playlist URL"))

        return@withContext try {
            val req = YoutubeDLRequest(url).apply {
                addOption("--flat-playlist")
                addOption("-J")
                addOption("--no-warnings")
                addOption("--socket-timeout", "25")
            }
            val res = YoutubeDL.getInstance().execute(req)
            val json = JSONObject(res.out)
            val title = json.optString("title", "YouTube Playlist")
            val entriesJson = json.optJSONArray("entries")
            val list = mutableListOf<PlaylistEntry>()

            if (entriesJson != null) {
                for (i in 0 until entriesJson.length()) {
                    val obj = entriesJson.optJSONObject(i) ?: continue
                    val id = obj.optString("id", "")
                    val entryTitle = obj.optString("title", "Untitled Video")
                    val durSec = obj.optDouble("duration", -1.0)
                    val rawEntryUrl = obj.optString("url", "")
                    val videoUrl = when {
                        rawEntryUrl.startsWith("http") -> rawEntryUrl
                        id.isNotBlank() -> "https://www.youtube.com/watch?v=$id"
                        else -> url
                    }
                    list.add(
                        PlaylistEntry(
                            index = i + 1,
                            id = id,
                            title = entryTitle,
                            duration = formatDuration(durSec),
                            url = videoUrl,
                        )
                    )
                }
            }
            Result.success(PlaylistResult(title = title, entries = list))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    suspend fun updateYtDlp(): Result<String> = withContext(Dispatchers.IO) {
        return@withContext try {
            val status = YoutubeDL.getInstance().updateYoutubeDL(context)
            Result.success(status?.name ?: "Updated")
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    private fun fetchOEmbedMeta(url: String): Pair<String, String>? {
        return try {
            val lower = url.lowercase()
            if (!lower.contains("youtube.com") && !lower.contains("youtu.be")) return null
            val encoded = URLEncoder.encode(url, "UTF-8")
            val conn = URL("https://www.youtube.com/oembed?url=$encoded&format=json")
                .openConnection() as HttpURLConnection
            conn.connectTimeout = 4000
            conn.readTimeout = 4000
            if (conn.responseCode != 200) return null
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val json = JSONObject(body)
            val title = json.optString("title", "")
            val thumb = json.optString("thumbnail_url", "")
            if (title.isNotBlank()) title to thumb else null
        } catch (_: Exception) {
            null
        }
    }

    private fun formatDuration(seconds: Double): String {
        if (seconds < 0 || seconds.isNaN()) return "--:--"
        val total = seconds.toLong()
        val h = total / 3600
        val m = (total % 3600) / 60
        val s = total % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
    }

    private fun updateTask(id: String, transform: (DownloadTask) -> DownloadTask) {
        _tasks.update { list ->
            list.map { if (it.id == id) transform(it) else it }
        }
    }
}

