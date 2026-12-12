package com.harshverma.ytvideodownloader

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import com.harshverma.ytvideodownloader.data.DownloadManager
import com.harshverma.ytvideodownloader.ui.MainScreen
import com.harshverma.ytvideodownloader.ui.theme.YtDownloaderTheme

class MainActivity : ComponentActivity() {
    private lateinit var downloadManager: DownloadManager
    private var sharedUrl by mutableStateOf<String?>(null)

    private val permissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { /* Permissions handled gracefully */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        downloadManager = DownloadManager(applicationContext)
        requestStoragePermissionIfNeeded()
        handleShareIntent(intent)

        val app = application as YtDownloaderApp
        setContent {
            YtDownloaderTheme {
                MainScreen(
                    engineStateFlow = app.engineState,
                    downloadManager = downloadManager,
                    incomingSharedUrl = sharedUrl,
                    onConsumeSharedUrl = { sharedUrl = null },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleShareIntent(intent)
    }

    private fun handleShareIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val text = intent.getStringExtra(Intent.EXTRA_TEXT)
            if (!text.isNullOrBlank()) {
                sharedUrl = downloadManager.cleanUrl(text)
            }
        }
    }

    private fun requestStoragePermissionIfNeeded() {
        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.Q) {
            val granted = ContextCompat.checkSelfPermission(
                this,
                Manifest.permission.WRITE_EXTERNAL_STORAGE,
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                permissionLauncher.launch(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE))
            }
        }
    }
}

