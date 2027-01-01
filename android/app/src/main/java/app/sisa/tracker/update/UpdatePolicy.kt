package app.sisa.tracker.update

const val UPDATE_CHECK_INTERVAL_MS: Long = 12L * 60 * 60 * 1000

fun isUpdateAvailable(latestCode: Long, installedCode: Int): Boolean = latestCode > installedCode

fun isSafeDownloadUrl(url: String): Boolean = url.startsWith("https://", ignoreCase = true)

fun shouldAutoCheck(lastCheckedAtMs: Long, nowMs: Long): Boolean =
    lastCheckedAtMs <= 0L ||
        nowMs < lastCheckedAtMs ||
        nowMs - lastCheckedAtMs >= UPDATE_CHECK_INTERVAL_MS

fun shouldShowUpdateNotice(availableCode: Long, skippedCode: Long, manual: Boolean): Boolean =
    manual || availableCode > skippedCode
