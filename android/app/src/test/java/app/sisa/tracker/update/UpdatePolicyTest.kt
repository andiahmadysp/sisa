package app.sisa.tracker.update

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdatePolicyTest {
    @Test
    fun newerServerVersionCodeIsAnUpdate() {
        assertTrue(isUpdateAvailable(latestCode = 2, installedCode = 1))
        assertFalse(isUpdateAvailable(latestCode = 1, installedCode = 1))
        assertFalse(isUpdateAvailable(latestCode = 1, installedCode = 2))
    }

    @Test
    fun onlyHttpsDownloadLinksAreOpened() {
        assertTrue(isSafeDownloadUrl("https://github.com/x/y/releases/download/v1/sisa.apk"))
        assertTrue(isSafeDownloadUrl("HTTPS://example.com/sisa.apk"))
        assertFalse(isSafeDownloadUrl("http://example.com/sisa.apk"))
        assertFalse(isSafeDownloadUrl("file:///sdcard/sisa.apk"))
        assertFalse(isSafeDownloadUrl("intent://scan/#Intent;end"))
        assertFalse(isSafeDownloadUrl(""))
    }

    @Test
    fun automaticCheckRunsAtMostOnceEveryTwelveHours() {
        val hour = 60L * 60 * 1000
        assertTrue(shouldAutoCheck(lastCheckedAtMs = 0, nowMs = 1_000))
        assertFalse(shouldAutoCheck(lastCheckedAtMs = 100 * hour, nowMs = 111 * hour))
        assertTrue(shouldAutoCheck(lastCheckedAtMs = 100 * hour, nowMs = 112 * hour))
    }

    @Test
    fun automaticCheckRecoversWhenTheClockMovedBack() {
        assertTrue(shouldAutoCheck(lastCheckedAtMs = 500, nowMs = 100))
    }

    @Test
    fun skippedVersionStaysQuietButNewerOneAndManualChecksShow() {
        assertFalse(shouldShowUpdateNotice(availableCode = 2, skippedCode = 2, manual = false))
        assertTrue(shouldShowUpdateNotice(availableCode = 3, skippedCode = 2, manual = false))
        assertTrue(shouldShowUpdateNotice(availableCode = 2, skippedCode = 0, manual = false))
        assertTrue(shouldShowUpdateNotice(availableCode = 2, skippedCode = 2, manual = true))
    }
}
