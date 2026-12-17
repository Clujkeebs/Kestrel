package sh.kestrel.android.voice

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

sealed interface VoiceState {
    data object Idle : VoiceState
    /** [level] is a 0..1 microphone level for the orb's pulse. */
    data class Listening(val level: Float, val partial: String) : VoiceState
    data object Processing : VoiceState
    data class Error(val message: String) : VoiceState
    data class Unavailable(val message: String) : VoiceState
}

/**
 * Thin wrapper over Android's [SpeechRecognizer].
 *
 * Prefers the on-device recognizer (API 31+, when the device has one) so commands work with no
 * network; otherwise uses the system default recognizer with EXTRA_PREFER_OFFLINE. Kestrel itself
 * has no INTERNET permission — if the device's recognizer needs the network, that is the
 * recognizer service's own connection, and failures are reported honestly.
 *
 * Must be created, used and destroyed on the main thread (SpeechRecognizer's contract).
 * Microphone permission is the caller's job: [start] must only be called once RECORD_AUDIO
 * is granted.
 */
class VoiceRecognizer(context: Context, private val onResult: (String) -> Unit) {

    private val appContext = context.applicationContext
    private val _state = MutableStateFlow<VoiceState>(VoiceState.Idle)
    val state: StateFlow<VoiceState> = _state.asStateFlow()

    private var recognizer: SpeechRecognizer? = null
    private var usingOnDevice = false
    /** Set when the on-device engine can't serve this language; we then use the default one. */
    private var onDeviceUnusable = false

    val isAvailable: Boolean
        get() = onDeviceAvailable() || SpeechRecognizer.isRecognitionAvailable(appContext)

    init {
        if (!isAvailable) _state.value = VoiceState.Unavailable(NO_RECOGNIZER)
    }

    private fun onDeviceAvailable(): Boolean =
        !onDeviceUnusable && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            runCatching { SpeechRecognizer.isOnDeviceRecognitionAvailable(appContext) }.getOrDefault(false)

    private fun obtain(): SpeechRecognizer? {
        recognizer?.let { return it }
        val created = runCatching {
            if (onDeviceAvailable()) {
                usingOnDevice = true
                SpeechRecognizer.createOnDeviceSpeechRecognizer(appContext)
            } else {
                usingOnDevice = false
                SpeechRecognizer.createSpeechRecognizer(appContext)
            }
        }.getOrNull() ?: return null
        created.setRecognitionListener(listener)
        recognizer = created
        return created
    }

    fun start() {
        if (!isAvailable) {
            _state.value = VoiceState.Unavailable(NO_RECOGNIZER)
            return
        }
        val r = obtain() ?: run {
            _state.value = VoiceState.Unavailable(NO_RECOGNIZER)
            return
        }
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
            putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, appContext.packageName)
        }
        try {
            r.cancel()
            r.startListening(intent)
            _state.value = VoiceState.Listening(0f, "")
        } catch (e: RuntimeException) {
            // SecurityException (permission revoked mid-session) or a dead recognizer service.
            releaseRecognizer()
            _state.value = VoiceState.Error("Could not start listening: ${e.message ?: e.javaClass.simpleName}")
        }
    }

    fun stop() {
        runCatching { recognizer?.stopListening() }
    }

    fun cancel() {
        runCatching { recognizer?.cancel() }
        if (_state.value !is VoiceState.Unavailable) _state.value = VoiceState.Idle
    }

    fun clearError() {
        if (_state.value is VoiceState.Error) _state.value = VoiceState.Idle
    }

    fun destroy() {
        releaseRecognizer()
    }

    private fun releaseRecognizer() {
        runCatching { recognizer?.destroy() }
        recognizer = null
    }

    private val listener = object : RecognitionListener {
        override fun onReadyForSpeech(params: Bundle?) {
            _state.value = VoiceState.Listening(0f, "")
        }

        override fun onBeginningOfSpeech() {}

        override fun onRmsChanged(rmsdB: Float) {
            val cur = _state.value as? VoiceState.Listening ?: return
            // rmsdB is roughly -2..10 on most engines.
            _state.value = cur.copy(level = ((rmsdB + 2f) / 12f).coerceIn(0f, 1f))
        }

        override fun onBufferReceived(buffer: ByteArray?) {}

        override fun onEndOfSpeech() {
            _state.value = VoiceState.Processing
        }

        override fun onError(error: Int) {
            if (error == SpeechRecognizer.ERROR_CLIENT || error == SpeechRecognizer.ERROR_RECOGNIZER_BUSY) {
                // Busy/client errors often leave the instance unusable; rebuild next time.
                releaseRecognizer()
            }
            if (usingOnDevice && error in ON_DEVICE_FALLBACK_ERRORS && SpeechRecognizer.isRecognitionAvailable(appContext)) {
                onDeviceUnusable = true
                releaseRecognizer()
                _state.value = VoiceState.Error("On-device speech isn't ready for your language. Tap the orb again to use the system recognizer.")
                return
            }
            _state.value = when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> VoiceState.Error("Didn't catch that. Tap the orb and try again.")
                else -> VoiceState.Error(describeError(error, usingOnDevice))
            }
        }

        override fun onResults(results: Bundle?) {
            val text = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim()
            if (text.isNullOrEmpty()) {
                _state.value = VoiceState.Error("Didn't catch that. Tap the orb and try again.")
            } else {
                _state.value = VoiceState.Idle
                onResult(text)
            }
        }

        override fun onPartialResults(partialResults: Bundle?) {
            val text = partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()
            val cur = _state.value as? VoiceState.Listening ?: return
            if (text.isNotBlank()) _state.value = cur.copy(partial = text)
        }

        override fun onEvent(eventType: Int, params: Bundle?) {}
    }

    companion object {
        /** ERROR_SERVER, ERROR_SERVER_DISCONNECTED(11), LANGUAGE_NOT_SUPPORTED(12), LANGUAGE_UNAVAILABLE(13). */
        private val ON_DEVICE_FALLBACK_ERRORS = setOf(SpeechRecognizer.ERROR_SERVER, 11, 12, 13)

        const val NO_RECOGNIZER =
            "No speech recognizer on this device. Install or enable a speech service (Settings > System > Languages > Speech) — or type commands instead."

        /** Constants added after API 29 are matched by value so this compiles for minSdk 29. */
        fun describeError(code: Int, onDevice: Boolean): String = when (code) {
            SpeechRecognizer.ERROR_AUDIO -> "Microphone error. Another app may be using it."
            SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "Microphone permission is off. Enable it in Settings to use voice."
            SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT ->
                if (onDevice) "Speech engine reported a network error." else "This device's speech engine needs the network and none is available. Type the command instead."
            SpeechRecognizer.ERROR_SERVER, 11 /* ERROR_SERVER_DISCONNECTED */ -> "The speech service stopped responding. Try again."
            SpeechRecognizer.ERROR_RECOGNIZER_BUSY -> "The speech service is busy. Try again in a moment."
            SpeechRecognizer.ERROR_CLIENT -> "Listening was interrupted."
            10 /* ERROR_TOO_MANY_REQUESTS */ -> "The speech service is rate-limiting. Try again shortly."
            12, 13 /* LANGUAGE_NOT_SUPPORTED / LANGUAGE_UNAVAILABLE */ -> "Your language isn't available for offline speech. Download it in the device's speech settings."
            else -> "Speech recognition failed (code $code)."
        }
    }
}
