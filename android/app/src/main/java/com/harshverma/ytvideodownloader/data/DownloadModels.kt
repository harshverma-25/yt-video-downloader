package com.harshverma.ytvideodownloader.data

enum class FormatPreset(val label: String, val args: List<String>) {
    BEST("BEST", listOf("-f", "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b")),
    MP4("MP4", listOf("-f", "bv*[vcodec^=avc]+ba[ext=m4a]/b")),
    MP3("MP3", listOf("--extract-audio", "--audio-format", "mp3", "--audio-quality", "0")),
}

enum class QualityOption(val label: String, val height: String?) {
    BEST("Best", null),
    Q2160("2160p", "2160"),
    Q1440("1440p", "1440"),
    Q1080("1080p", "1080"),
    Q720("720p", "720"),
    Q480("480p", "480"),
    Q360("360p", "360"),
}

enum class DownloadStatus {
    QUEUED,
    RESOLVING,
    DOWNLOADING,
    FINISHED,
    ERROR,
    CANCELLED,
}

data class DownloadTask(
    val id: String,
    val url: String,
    val title: String,
    val preset: FormatPreset,
    val quality: QualityOption,
    val isSingleTab: Boolean = true,
    val status: DownloadStatus = DownloadStatus.QUEUED,
    val progress: Float = 0f,
    val etaSeconds: Long = -1L,
    val statusLine: String = "Queued",
    val error: String? = null,
    val thumbnailUrl: String? = null,
)

data class PlaylistEntry(
    val index: Int,
    val id: String,
    val title: String,
    val duration: String,
    val url: String,
)

data class PlaylistResult(
    val title: String,
    val entries: List<PlaylistEntry>,
)

data class AppSettings(
    val updateYtDlpOnLaunch: Boolean = false,
    val noPlaylistSingle: Boolean = true,
    val embedThumbnail: Boolean = false,
    val embedChapters: Boolean = false,
    val sponsorBlock: Boolean = false,
)

