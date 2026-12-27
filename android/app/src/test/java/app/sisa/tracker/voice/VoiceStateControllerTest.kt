package app.sisa.tracker.voice

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Covers every failure/fallback row in PRD Section 5.6.
 */
class VoiceStateControllerTest {
    @Test
    fun no_speech_then_two_failures_in_a_row() {
        val first = VoiceStateController.onError(VoiceUiFeedback(), VoiceErrorKind.NO_MATCH)
        assertTrue(first.failed)
        assertEquals("Didn't catch that", first.placeholder)
        assertEquals(1, first.consecutiveFailures)

        val second = VoiceStateController.onError(first, VoiceErrorKind.SPEECH_TIMEOUT)
        assertTrue(second.failed)
        assertEquals("Type it, or move somewhere quieter", second.placeholder)
        assertEquals(2, second.consecutiveFailures)

        val reset = VoiceStateController.onSuccess(second)
        assertFalse(reset.failed)
        assertEquals(0, reset.consecutiveFailures)
    }

    @Test
    fun permission_denied_and_missing_model_and_busy_and_cancel() {
        val denied = VoiceStateController.onError(VoiceUiFeedback(), VoiceErrorKind.PERMISSION_DENIED)
        assertTrue(denied.permissionDenied)

        val missing = VoiceStateController.onError(VoiceUiFeedback(), VoiceErrorKind.MODEL_MISSING)
        assertTrue(missing.showDownloadButton)

        val busy = VoiceStateController.onError(VoiceUiFeedback(), VoiceErrorKind.BUSY_OR_CRASHED)
        assertEquals("Voice is not available right now", busy.placeholder)

        val cancelled = VoiceStateController.onError(busy, VoiceErrorKind.CANCELLED)
        assertFalse(cancelled.failed)
    }

    @Test
    fun fallback_messages_match_prd() {
        assertEquals("Check amount", VoiceStateController.onReasonFallback("ambiguous"))
        assertEquals("Check amount", VoiceStateController.onReasonFallback("above_limit"))
        assertEquals("Add an amount, like kopi 18", VoiceStateController.onReasonFallback("no_amount"))
        assertEquals("Check items and tap Send", VoiceStateController.onReasonFallback("multiple_items"))
    }
}
