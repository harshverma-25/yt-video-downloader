package com.harshverma.ytvideodownloader.data

enum class FormatPreset(val label: String) {
    BEST("BEST"),
    MP4("MP4"),
    AUDIO("M4A"),
}

enum class QualityOption(val label: String, val height: Int?) {
    BEST("Best", null),
    Q2160("2160p", 2160),
    Q1440("1440p", 1440),
    Q1080("1080p", 1080),
    Q720("720p", 720),
    Q480("480p", 480),
    Q360("360p", 360),
}

enum class DownloadStatus {
    QUEUED,
    RESOLVING,
    DOWNLOADING,
    MUXING,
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
    val preferMuxedHighRes: Boolean = true,
    val sanitizeFilenames: Boolean = true,
)
