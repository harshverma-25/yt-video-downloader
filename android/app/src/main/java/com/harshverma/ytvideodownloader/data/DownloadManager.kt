package com.harshverma.ytvideodownloader.data

import android.content.Context
import android.media.MediaScannerConnection
import android.os.Environment
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Call
import okhttp3.Request
import org.schabi.newpipe.extractor.MediaFormat
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.playlist.PlaylistInfo
import org.schabi.newpipe.extractor.stream.AudioStream
import org.schabi.newpipe.extractor.stream.StreamInfo
import org.schabi.newpipe.extractor.stream.StreamInfoItem
import org.schabi.newpipe.extractor.stream.VideoStream
import java.io.File
import java.io.FileOutputStream
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

class DownloadManager(private val context: Context) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val activeCalls = ConcurrentHashMap<String, Call>()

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
            statusLine = "Extracting stream...",
        )

        _tasks.update { listOf(task) + it }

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
                statusLine = "Retrying...",
                error = null,
            )
        }
        scope.launch {
            runDownload(existing, settings)
        }
    }

    fun cancel(taskId: String) {
        activeCalls.remove(taskId)?.cancel()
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
        val cacheDir = File(context.cacheDir, "mux_${task.id}").apply { mkdirs() }

        try {
            val service = NewPipe.getServiceByUrl(task.url)
            val info = StreamInfo.getInfo(service, task.url)

            val safeTitle = sanitizeFilename(info.name ?: task.title, settings.sanitizeFilenames)
            val thumb = info.thumbnails.maxByOrNull { it.width }?.url

            updateTask(task.id) {
                it.copy(
                    title = info.name ?: it.title,
                    thumbnailUrl = thumb,
                    status = DownloadStatus.DOWNLOADING,
                    statusLine = "Starting download...",
                )
            }

            if (task.preset == FormatPreset.AUDIO) {
                val audioStream = pickBestAudio(info.audioStreams)
                    ?: throw IllegalStateException("No compatible M4A audio stream found")
                val ext = audioStream.format?.suffix ?: "m4a"
                val outFile = uniqueFile(outDir, safeTitle, ext)
                streamToFile(task.id, audioStream.content, outFile, 0f, 1f, "Downloading audio")
                finishTask(task.id, outFile)
                return
            }

            val targetHeight = task.quality.height
            val progressive = pickProgressiveVideo(info.videoStreams, targetHeight)
            val adaptiveVideo = pickAdaptiveMp4Video(info.videoOnlyStreams, targetHeight)
            val audioStream = pickBestAudio(info.audioStreams)

            val shouldMux = settings.preferMuxedHighRes &&
                adaptiveVideo != null &&
                audioStream != null &&
                (progressive == null || adaptiveVideo.height > progressive.height)

            if (shouldMux && adaptiveVideo != null && audioStream != null) {
                val tmpVideo = File(cacheDir, "video.mp4")
                val tmpAudio = File(cacheDir, "audio.m4a")
                val outFile = uniqueFile(outDir, safeTitle, "mp4")

                streamToFile(task.id, adaptiveVideo.content, tmpVideo, 0f, 0.75f, "Downloading ${adaptiveVideo.resolution}")
                if (isCancelled(task.id)) return

                streamToFile(task.id, audioStream.content, tmpAudio, 0.75f, 0.92f, "Downloading audio")
                if (isCancelled(task.id)) return

                updateTask(task.id) {
                    it.copy(
                        status = DownloadStatus.MUXING,
                        progress = 0.95f,
                        statusLine = "Muxing MP4...",
                    )
                }
                MediaMuxerHelper.muxMp4(tmpVideo, tmpAudio, outFile)
                finishTask(task.id, outFile)
            } else if (progressive != null) {
                val ext = progressive.format?.suffix ?: "mp4"
                val outFile = uniqueFile(outDir, safeTitle, ext)
                streamToFile(task.id, progressive.content, outFile, 0f, 1f, "Downloading ${progressive.resolution}")
                finishTask(task.id, outFile)
            } else {
                throw IllegalStateException("No downloadable video stream found")
            }
        } catch (e: Exception) {
            if (!isCancelled(task.id)) {
                updateTask(task.id) {
                    it.copy(
                        status = DownloadStatus.ERROR,
                        statusLine = "Failed",
                        error = e.message ?: "Download failed",
                    )
                }
            }
        } finally {
            activeCalls.remove(task.id)
            cacheDir.deleteRecursively()
        }
    }

    private fun finishTask(taskId: String, outFile: File) {
        if (isCancelled(taskId)) {
            outFile.delete()
            return
        }
        updateTask(taskId) {
            it.copy(
                status = DownloadStatus.FINISHED,
                progress = 1f,
                statusLine = "Saved: ${outFile.name}",
            )
        }
        MediaScannerConnection.scanFile(
            context,
            arrayOf(outFile.absolutePath),
            null,
            null,
        )
    }

    private fun streamToFile(
        taskId: String,
        url: String,
        dest: File,
        progressStart: Float,
        progressEnd: Float,
        label: String,
    ) {
        val req = Request.Builder()
            .url(url)
            .header("User-Agent", "Mozilla/5.0")
            .build()
        val call = OkHttpDownloader.instance.client.newCall(req)
        activeCalls[taskId] = call

        call.execute().use { resp ->
            if (!resp.isSuccessful) {
                throw IllegalStateException("HTTP ${resp.code} while downloading stream")
            }
            val body = resp.body ?: throw IllegalStateException("Empty response body")
            val total = body.contentLength()
            var downloaded = 0L
            var lastUiUpdate = 0L
            val buffer = ByteArray(64 * 1024)

            body.byteStream().use { input ->
                FileOutputStream(dest).use { output ->
                    while (true) {
                        if (isCancelled(taskId)) return
                        val read = input.read(buffer)
                        if (read == -1) break
                        output.write(buffer, 0, read)
                        downloaded += read

                        val now = System.currentTimeMillis()
                        if (now - lastUiUpdate >= 120) {
                            lastUiUpdate = now
                            val frac = if (total > 0) downloaded.toFloat() / total else 0f
                            val mapped = progressStart + (progressEnd - progressStart) * frac
                            val pct = (mapped * 100).toInt().coerceIn(0, 100)
                            val mb = downloaded / (1024f * 1024f)
                            updateTask(taskId) {
                                it.copy(
                                    progress = mapped.coerceIn(0f, 1f),
                                    statusLine = "$label · ${"%.1f".format(mb)} MB ($pct%)",
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    private fun pickProgressiveVideo(streams: List<VideoStream>, targetHeight: Int?): VideoStream? {
        val mp4s = streams.filter { it.format == MediaFormat.MPEG_4 }
        val pool = mp4s.ifEmpty { streams }
        return if (targetHeight == null) {
            pool.maxByOrNull { it.height }
        } else {
            pool.filter { it.height <= targetHeight }.maxByOrNull { it.height }
                ?: pool.minByOrNull { it.height }
        }
    }

    private fun pickAdaptiveMp4Video(streams: List<VideoStream>, targetHeight: Int?): VideoStream? {
        val mp4s = streams.filter { it.format == MediaFormat.MPEG_4 }
        if (mp4s.isEmpty()) return null
        return if (targetHeight == null) {
            mp4s.maxByOrNull { it.height }
        } else {
            mp4s.filter { it.height <= targetHeight }.maxByOrNull { it.height }
                ?: mp4s.minByOrNull { it.height }
        }
    }

    private fun pickBestAudio(streams: List<AudioStream>): AudioStream? {
        val m4as = streams.filter { it.format == MediaFormat.M4A }
        return (m4as.ifEmpty { streams }).maxByOrNull { it.averageBitrate }
    }

    suspend fun fetchPlaylist(rawUrl: String): Result<PlaylistResult> = withContext(Dispatchers.IO) {
        val url = cleanUrl(rawUrl)
        if (url.isEmpty()) return@withContext Result.failure(IllegalArgumentException("Invalid playlist URL"))

        return@withContext try {
            val service = NewPipe.getServiceByUrl(url)
            val info = PlaylistInfo.getInfo(service, url)
            val entries = info.relatedItems
                .filterIsInstance<StreamInfoItem>()
                .mapIndexed { idx, item ->
                    PlaylistEntry(
                        index = idx + 1,
                        id = item.url,
                        title = item.name ?: "Untitled Video",
                        duration = formatDuration(item.duration),
                        url = item.url,
                    )
                }
            Result.success(PlaylistResult(title = info.name ?: "YouTube Playlist", entries = entries))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    private fun isCancelled(taskId: String): Boolean =
        _tasks.value.find { it.id == taskId }?.status == DownloadStatus.CANCELLED

    private fun sanitizeFilename(name: String, sanitize: Boolean): String {
        val cleaned = if (sanitize) {
            name.replace(Regex("""[\\/:*?"<>|]"""), "_").trim()
        } else {
            name.replace(Regex("""[/\\]"""), "_").trim()
        }
        return cleaned.ifBlank { "video" }.take(120)
    }

    private fun uniqueFile(dir: File, base: String, ext: String): File {
        var candidate = File(dir, "$base.$ext")
        var counter = 1
        while (candidate.exists()) {
            candidate = File(dir, "$base ($counter).$ext")
            counter++
        }
        return candidate
    }

    private fun formatDuration(seconds: Long): String {
        if (seconds < 0) return "--:--"
        val h = seconds / 3600
        val m = (seconds % 3600) / 60
        val s = seconds % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
    }

    private fun updateTask(id: String, transform: (DownloadTask) -> DownloadTask) {
        _tasks.update { list ->
            list.map { if (it.id == id) transform(it) else it }
        }
    }
}
