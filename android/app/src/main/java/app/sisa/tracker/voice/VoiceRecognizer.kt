package app.sisa.tracker.voice

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.ModelDownloadListener
import android.speech.RecognitionListener
import android.speech.RecognitionSupport
import android.speech.RecognitionSupportCallback
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.core.content.ContextCompat
import java.util.Locale

enum class VoiceModelStatus {
    UNKNOWN,
    INSTALLED,
    PENDING_DOWNLOAD,
    NEEDS_DOWNLOAD,
    UNSUPPORTED,
}

enum class VoiceErrorKind {
    NO_MATCH,
    SPEECH_TIMEOUT,
    BUSY_OR_CRASHED,
    PERMISSION_DENIED,
    MODEL_MISSING,
    CANCELLED,
}

sealed interface VoiceEvent {
    data object Ready : VoiceEvent
    data class Partial(val text: String) : VoiceEvent
    data class Results(val candidates: List<String>) : VoiceEvent
    data class Error(val kind: VoiceErrorKind) : VoiceEvent
    data class ModelStatus(val status: VoiceModelStatus) : VoiceEvent
}

interface VoiceRecognizer {
    fun checkIndonesianSupport(onResult: (VoiceModelStatus) -> Unit)
    fun downloadIndonesianModel(onResult: (VoiceModelStatus) -> Unit)
    fun startListening(biasingStrings: List<String>, onEvent: (VoiceEvent) -> Unit)
    fun stopListening()
    fun cancel()
    fun destroy()
}

/**
 * Pure Kotlin state reducer mapping every voice scenario in PRD Section 5.6
 * without modal error dialogs.
 */
data class VoiceUiFeedback(
    val placeholder: String = "Type kopi 18",
    val failed: Boolean = false,
    val consecutiveFailures: Int = 0,
    val showDownloadButton: Boolean = false,
    val permissionDenied: Boolean = false,
)

object VoiceStateController {
    fun onError(previous: VoiceUiFeedback, kind: VoiceErrorKind): VoiceUiFeedback {
        return when (kind) {
            VoiceErrorKind.NO_MATCH, VoiceErrorKind.SPEECH_TIMEOUT -> {
                val count = previous.consecutiveFailures + 1
                val message = if (count >= 2) {
                    "Type it, or move somewhere quieter"
                } else {
                    "Didn't catch that"
                }
                previous.copy(
                    placeholder = message,
                    failed = true,
                    consecutiveFailures = count,
                )
            }
            VoiceErrorKind.BUSY_OR_CRASHED -> previous.copy(
                placeholder = "Voice is not available right now",
                failed = true,
                consecutiveFailures = previous.consecutiveFailures + 1,
            )
            VoiceErrorKind.PERMISSION_DENIED -> previous.copy(
                placeholder = "Allow microphone to speak",
                failed = true,
                permissionDenied = true,
            )
            VoiceErrorKind.MODEL_MISSING -> previous.copy(
                placeholder = "Download Indonesian voice",
                failed = true,
                showDownloadButton = true,
            )
            VoiceErrorKind.CANCELLED -> previous.copy(
                placeholder = "Type kopi 18",
                failed = false,
            )
        }
    }

    fun onSuccess(previous: VoiceUiFeedback): VoiceUiFeedback = previous.copy(
        placeholder = "Type kopi 18",
        failed = false,
        consecutiveFailures = 0,
    )

    fun onModelStatus(previous: VoiceUiFeedback, status: VoiceModelStatus): VoiceUiFeedback =
        previous.copy(
            showDownloadButton = status == VoiceModelStatus.NEEDS_DOWNLOAD,
        )

    fun onReasonFallback(reason: String): String = when (reason) {
        "no_amount" -> "Add an amount, like kopi 18"
        "above_limit", "ambiguous" -> "Check amount"
        "multiple_items" -> "Check items and tap Send"
        "confirm_enabled" -> "Check words and tap Send"
        else -> "Type kopi 18"
    }
}

/**
 * Android 13+ on-device SpeechRecognizer wrapper for Indonesian (`id-ID`).
 * Stores no audio and sends no audio (PRD Section 5.5).
 */
class AndroidOnDeviceVoiceRecognizer(
    private val context: Context,
) : VoiceRecognizer {
    private var recognizer: SpeechRecognizer? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private var silenceRunnable: Runnable? = null
    private var currentCallback: ((VoiceEvent) -> Unit)? = null
    private val idLocaleTag = Locale.forLanguageTag("id-ID").toLanguageTag()

    private fun buildIntent(biasingStrings: List<String> = emptyList()): Intent =
        Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, idLocaleTag)
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 3)
            if (biasingStrings.isNotEmpty()) {
                putStringArrayListExtra(
                    RecognizerIntent.EXTRA_BIASING_STRINGS,
                    ArrayList(biasingStrings.take(25)),
                )
            }
        }

    private fun ensureRecognizer(): SpeechRecognizer? {
        if (recognizer != null) return recognizer
        if (!SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) return null
        return runCatching { SpeechRecognizer.createOnDeviceSpeechRecognizer(context) }
            .getOrNull()
            ?.also { recognizer = it }
    }

    override fun checkIndonesianSupport(onResult: (VoiceModelStatus) -> Unit) {
        val sr = ensureRecognizer()
        if (sr == null) {
            onResult(VoiceModelStatus.UNSUPPORTED)
            return
        }
        val executor = ContextCompat.getMainExecutor(context)
        runCatching {
            sr.checkRecognitionSupport(
                buildIntent(),
                executor,
                object : RecognitionSupportCallback {
                    override fun onSupportResult(support: RecognitionSupport) {
                        val status = when {
                            support.installedOnDeviceLanguages.any { it.startsWith("id", ignoreCase = true) } ->
                                VoiceModelStatus.INSTALLED
                            support.pendingOnDeviceLanguages.any { it.startsWith("id", ignoreCase = true) } ->
                                VoiceModelStatus.PENDING_DOWNLOAD
                            support.supportedOnDeviceLanguages.any { it.startsWith("id", ignoreCase = true) } ->
                                VoiceModelStatus.NEEDS_DOWNLOAD
                            else -> VoiceModelStatus.UNSUPPORTED
                        }
                        onResult(status)
                    }

                    override fun onError(error: Int) {
                        onResult(VoiceModelStatus.UNKNOWN)
                    }
                },
            )
        }.onFailure {
            onResult(VoiceModelStatus.UNSUPPORTED)
        }
    }

    override fun downloadIndonesianModel(onResult: (VoiceModelStatus) -> Unit) {
        val sr = ensureRecognizer()
        if (sr == null) {
            onResult(VoiceModelStatus.UNSUPPORTED)
            return
        }
        val executor = ContextCompat.getMainExecutor(context)
        runCatching {
            sr.triggerModelDownload(
                buildIntent(),
                executor,
                object : ModelDownloadListener {
                    override fun onProgress(completedPercent: Int) = Unit
                    override fun onSuccess() {
                        // PRD Section 5.5: re-check support after model download finishes.
                        checkIndonesianSupport(onResult)
                    }
                    override fun onScheduled() {
                        onResult(VoiceModelStatus.PENDING_DOWNLOAD)
                    }
                    override fun onError(error: Int) {
                        onResult(VoiceModelStatus.NEEDS_DOWNLOAD)
                    }
                },
            )
        }.onFailure {
            onResult(VoiceModelStatus.UNSUPPORTED)
        }
    }

    override fun startListening(biasingStrings: List<String>, onEvent: (VoiceEvent) -> Unit) {
        cancelSilenceTimer()
        currentCallback = onEvent

        val sr = ensureRecognizer()
        if (sr == null) {
            onEvent(VoiceEvent.Error(VoiceErrorKind.BUSY_OR_CRASHED))
            return
        }

        sr.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) {
                currentCallback?.invoke(VoiceEvent.Ready)
                scheduleSilenceTimeout()
            }

            override fun onBeginningOfSpeech() {
                cancelSilenceTimer()
            }

            override fun onRmsChanged(rmsdB: Float) = Unit
            override fun onBufferReceived(buffer: ByteArray?) = Unit
            override fun onEndOfSpeech() {
                cancelSilenceTimer()
            }

            override fun onError(error: Int) {
                cancelSilenceTimer()
                val cb = currentCallback
                currentCallback = null
                val kind = when (error) {
                    SpeechRecognizer.ERROR_NO_MATCH -> VoiceErrorKind.NO_MATCH
                    SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> VoiceErrorKind.SPEECH_TIMEOUT
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> VoiceErrorKind.PERMISSION_DENIED
                    SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED,
                    SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE,
                    -> VoiceErrorKind.MODEL_MISSING
                    SpeechRecognizer.ERROR_RECOGNIZER_BUSY,
                    SpeechRecognizer.ERROR_SERVER,
                    SpeechRecognizer.ERROR_CLIENT,
                    SpeechRecognizer.ERROR_AUDIO,
                    -> VoiceErrorKind.BUSY_OR_CRASHED
                    else -> VoiceErrorKind.NO_MATCH
                }
                if (kind == VoiceErrorKind.BUSY_OR_CRASHED) {
                    // Recreate recognizer on the next attempt after a crash/busy failure.
                    destroy()
                }
                cb?.invoke(VoiceEvent.Error(kind))
            }

            override fun onResults(results: Bundle?) {
                cancelSilenceTimer()
                val cb = currentCallback
                currentCallback = null
                val list = results
                    ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                    ?.filter { it.isNotBlank() }
                    .orEmpty()
                if (list.isEmpty()) {
                    cb?.invoke(VoiceEvent.Error(VoiceErrorKind.NO_MATCH))
                } else {
                    cb?.invoke(VoiceEvent.Results(list))
                }
            }

            override fun onPartialResults(partialResults: Bundle?) {
                val partial = partialResults
                    ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                    ?.firstOrNull()
                    ?.trim()
                if (!partial.isNullOrEmpty()) {
                    cancelSilenceTimer()
                    currentCallback?.invoke(VoiceEvent.Partial(partial))
                }
            }

            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })

        runCatching {
            sr.startListening(buildIntent(biasingStrings))
        }.onFailure {
            val cb = currentCallback
            currentCallback = null
            destroy()
            cb?.invoke(VoiceEvent.Error(VoiceErrorKind.BUSY_OR_CRASHED))
        }
    }

    override fun stopListening() {
        cancelSilenceTimer()
        try { recognizer?.stopListening() } catch (_: Exception) {}
    }

    override fun cancel() {
        cancelSilenceTimer()
        val cb = currentCallback
        currentCallback = null
        try { recognizer?.cancel() } catch (_: Exception) {}
        cb?.invoke(VoiceEvent.Error(VoiceErrorKind.CANCELLED))
    }

    override fun destroy() {
        cancelSilenceTimer()
        currentCallback = null
        try { recognizer?.destroy() } catch (_: Exception) {}
        recognizer = null
    }

    private fun scheduleSilenceTimeout() {
        // PRD Section 5.4 rule 2: No speech for 5 seconds stops the microphone.
        val runnable = Runnable {
            val cb = currentCallback
            currentCallback = null
            try { recognizer?.cancel() } catch (_: Exception) {}
            cb?.invoke(VoiceEvent.Error(VoiceErrorKind.SPEECH_TIMEOUT))
        }
        silenceRunnable = runnable
        mainHandler.postDelayed(runnable, SILENCE_TIMEOUT_MS)
    }

    private fun cancelSilenceTimer() {
        silenceRunnable?.let { mainHandler.removeCallbacks(it) }
        silenceRunnable = null
    }

    companion object {
        const val SILENCE_TIMEOUT_MS = 5_000L
    }
}
