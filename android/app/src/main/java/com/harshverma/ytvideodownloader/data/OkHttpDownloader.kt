package com.harshverma.ytvideodownloader.data

import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.RequestBody.Companion.toRequestBody
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

class OkHttpDownloader private constructor() : Downloader() {
    val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(20, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    @Throws(IOException::class)
    override fun execute(request: Request): Response {
        val method = request.httpMethod()
        val url = request.url()
        val headers = request.headers()
        val dataToSend = request.dataToSend()

        val body = dataToSend?.let {
            val mimeType = headers["Content-Type"]?.firstOrNull() ?: "application/octet-stream"
            it.toRequestBody(mimeType.toMediaType())
        }

        val builder = okhttp3.Request.Builder()
            .url(url)
            .method(method, body)

        for ((key, values) in headers) {
            for (value in values) {
                builder.addHeader(key, value)
            }
        }

        client.newCall(builder.build()).execute().use { okResp ->
            val responseBody = okResp.body?.string()
            val responseHeaders = mutableMapOf<String, List<String>>()
            for (name in okResp.headers.names()) {
                responseHeaders[name] = okResp.headers.values(name)
            }
            return Response(
                okResp.code,
                okResp.message,
                responseHeaders,
                responseBody,
                okResp.request.url.toString(),
            )
        }
    }

    companion object {
        val instance: OkHttpDownloader by lazy { OkHttpDownloader() }
    }
}

