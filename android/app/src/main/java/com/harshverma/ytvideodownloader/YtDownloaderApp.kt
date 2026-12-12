package com.harshverma.ytvideodownloader

import android.app.Application
import android.util.Log
import com.harshverma.ytvideodownloader.data.OkHttpDownloader
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.schabi.newpipe.extractor.NewPipe

sealed interface EngineState {
    data object Initializing : EngineState
    data object Ready : EngineState
    data class Error(val message: String) : EngineState
}

class YtDownloaderApp : Application() {
    private val _engineState = MutableStateFlow<EngineState>(EngineState.Initializing)
    val engineState: StateFlow<EngineState> = _engineState.asStateFlow()

    override fun onCreate() {
        super.onCreate()
        try {
            NewPipe.init(OkHttpDownloader.instance)
            _engineState.value = EngineState.Ready
        } catch (e: Exception) {
            Log.e("YtDownloaderApp", "Failed to initialize NewPipeExtractor", e)
            _engineState.value = EngineState.Error(e.message ?: "Initialization failed")
        }
    }
}
