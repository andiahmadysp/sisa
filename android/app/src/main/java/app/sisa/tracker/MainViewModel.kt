package app.sisa.tracker

import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.sisa.tracker.data.SessionStore
import app.sisa.tracker.data.StoredSession
import app.sisa.tracker.update.isSafeDownloadUrl
import app.sisa.tracker.update.isUpdateAvailable
import app.sisa.tracker.update.shouldAutoCheck
import app.sisa.tracker.update.shouldShowUpdateNotice
import app.sisa.tracker.voice.AndroidOnDeviceVoiceRecognizer
import app.sisa.tracker.voice.VoiceErrorKind
import app.sisa.tracker.voice.VoiceEvent
import app.sisa.tracker.voice.VoiceModelStatus
import app.sisa.tracker.voice.VoiceRecognizer
import app.sisa.tracker.voice.VoiceStateController
import app.sisa.tracker.voice.VoiceUiFeedback
import java.io.File
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.sisa_core.BudgetSnapshot
import uniffi.sisa_core.Entry
import uniffi.sisa_core.EntryFilter
import uniffi.sisa_core.ExportPreview
import uniffi.sisa_core.ExportSheets
import uniffi.sisa_core.HistoryDayGroup
import uniffi.sisa_core.HistoryNameGroup
import uniffi.sisa_core.HomeSnapshot
import uniffi.sisa_core.ParseResult
import uniffi.sisa_core.Period
import uniffi.sisa_core.RecurringRule
import uniffi.sisa_core.RepeatChip
import uniffi.sisa_core.SisaCore
import uniffi.sisa_core.SpendingReport
import uniffi.sisa_core.UserSettings
import uniffi.sisa_core.currentJakartaDate

enum class SisaDestination {
    LOGIN,
    HOME,
    MONTH,
    HISTORY,
    SETTINGS,
}

enum class HistoryPeriodFilter {
    ALL_TIME,
    THIS_CYCLE,
    LAST_CYCLE,
    CUSTOM,
    REPORT, // the period picked in the Month report
}

data class ToastState(
    val entry: Entry,
    val isDeleted: Boolean = false,
)

internal object SisaDateFormats {
    val titleFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("EEEE, d MMM")
    val dayLabelFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("EEE, d MMM")
    val jakartaZone: ZoneId = ZoneId.of("Asia/Jakarta")
}

data class SisaUiState(
    val ready: Boolean = false,
    val destination: SisaDestination = SisaDestination.LOGIN,
    val session: StoredSession = StoredSession(null, null, null, "", false, false),
    val authLoading: Boolean = false,
    val authError: String? = null,
    val todayIso: String = LocalDate.now(SisaDateFormats.jakartaZone).toString(),
    val dateTitle: String = "",
    val home: HomeSnapshot? = null,
    val previewBudget: BudgetSnapshot? = null,
    val report: SpendingReport? = null,
    val reportPeriod: Period? = null, // null follows the current month
    val entryMonths: List<String> = emptyList(), // YYYY-MM, oldest first
    val settings: UserSettings? = null,
    val recurringRules: List<RecurringRule> = emptyList(),
    val historyQuery: String = "",
    val historyPeriod: HistoryPeriodFilter = HistoryPeriodFilter.ALL_TIME,
    val historyCustomFrom: String? = null,
    val historyCustomTo: String? = null,
    val historyReport: SpendingReport? = null, // set while historyPeriod is REPORT
    val historyCategoryId: String? = null,
    val historyGroupByDay: Boolean = true,
    val historyDayGroups: List<HistoryDayGroup> = emptyList(),
    val historyNameGroups: List<HistoryNameGroup> = emptyList(),
    val historyTotalSpent: Long = 0L,
    val historyEntryCount: Long = 0L,
    val editingEntry: Entry? = null,
    val inputText: String = "",
    val isTyping: Boolean = false,
    val parsedPreview: ParseResult? = null,
    val isListening: Boolean = false,
    val partialTranscript: String = "",
    val voiceFeedback: VoiceUiFeedback = VoiceUiFeedback(),
    val voiceModelStatus: VoiceModelStatus = VoiceModelStatus.UNKNOWN,
    val toast: ToastState? = null,
    val pickingCategory: Boolean = false,
    val syncStatusMessage: String? = null,
    val updateStatusMessage: String? = null,
    val updateAvailable: Boolean = false,
    val updateOffer: UpdateOffer? = null,
    val needsMicPermission: Boolean = false,
    val hapticEventId: Long = 0L,
    val hapticKind: HapticKind = HapticKind.NONE,
)

data class UpdateOffer(
    val version: String,
    val versionCode: Long,
    val notes: String,
    val downloadUrl: String,
)

enum class HapticKind {
    NONE,
    READY,
    SAVED,
    FAILED,
}

internal fun sisaCycleBounds(date: LocalDate, periodStartDay: Int): Pair<LocalDate, LocalDate> {
    val startDom = periodStartDay.coerceIn(1, 31)
    val thisMonthStart = date.withDayOfMonth(startDom.coerceAtMost(date.lengthOfMonth()))
    val periodStart = if (!date.isBefore(thisMonthStart)) {
        thisMonthStart
    } else {
        val prev = date.withDayOfMonth(1).minusMonths(1)
        prev.withDayOfMonth(startDom.coerceAtMost(prev.lengthOfMonth()))
    }
    val next = periodStart.withDayOfMonth(1).plusMonths(1)
    val nextStart = next.withDayOfMonth(startDom.coerceAtMost(next.lengthOfMonth()))
    return periodStart to nextStart.minusDays(1)
}

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val app = application as SisaApplication
    private val core: SisaCore = app.core
    private val sessionStore: SessionStore = app.sessionStore
    private val voice: VoiceRecognizer = AndroidOnDeviceVoiceRecognizer(application)

    private val _state = MutableStateFlow(SisaUiState())
    val state: StateFlow<SisaUiState> = _state.asStateFlow()

    private var toastTimerJob: Job? = null
    private var parseJob: Job? = null
    private var historyJob: Job? = null
    private var monthJob: Job? = null
    private var syncJob: Job? = null
    private var syncDelayJob: Job? = null
    private var syncAgainPending: Boolean = false
    private var voiceStartedAtMs: Long = 0L
    private var pendingSpeakShortcut: Boolean = false

    init {
        viewModelScope.launch {
            val stored = withContext(Dispatchers.IO) { sessionStore.current() }
            val todayIso = withContext(Dispatchers.IO) { currentJakartaDate() }
            val hasAuth = !stored.token.isNullOrBlank() || stored.offlineMode
            if (hasAuth) {
                val uid = stored.userId ?: "local"
                val uname = stored.username ?: "local"
                withContext(Dispatchers.IO) {
                    core.ensureUser(uid, uname)
                }
                val startDest = refreshAll(todayIso, stored.offlineMode, stored.token)
                    .let { if (it) SisaDestination.SETTINGS else SisaDestination.HOME }
                _state.update {
                    it.copy(
                        ready = true,
                        session = stored,
                        todayIso = todayIso,
                        dateTitle = formatDateTitle(todayIso),
                        destination = if (pendingSpeakShortcut) SisaDestination.HOME else startDest,
                    )
                }
                checkVoiceModel()
                if (!stored.offlineMode && !stored.token.isNullOrBlank()) {
                    syncNow()
                    checkForUpdatesOnLaunch()
                }
                if (pendingSpeakShortcut) {
                    pendingSpeakShortcut = false
                    requestSpeak()
                }
            } else {
                _state.update {
                    it.copy(
                        ready = true,
                        session = stored,
                        todayIso = todayIso,
                        dateTitle = formatDateTitle(todayIso),
                        destination = SisaDestination.LOGIN,
                    )
                }
            }
        }
    }

    fun signIn(serverUrl: String, username: String, password: String) {
        val cleanUrl = serverUrl.trim().trimEnd('/')
        if (cleanUrl.isBlank()) {
            _state.update { it.copy(authError = "Tap 'Set server URL' first, or use offline mode") }
            return
        }
        val schemeOk = if (BuildConfig.DEBUG) {
            cleanUrl.startsWith("https://", ignoreCase = true) ||
                cleanUrl.startsWith("http://", ignoreCase = true)
        } else {
            cleanUrl.startsWith("https://", ignoreCase = true)
        }
        if (!schemeOk) {
            _state.update {
                it.copy(
                    authError = if (BuildConfig.DEBUG) {
                        "Server URL must start with http:// or https://"
                    } else {
                        "Server URL must start with https://"
                    },
                )
            }
            return
        }
        viewModelScope.launch {
            _state.update { it.copy(authLoading = true, authError = null) }
            val result = withContext(Dispatchers.IO) {
                runCatching { core.signIn(cleanUrl, username.trim(), password) }
            }
            result.onSuccess { auth ->
                sessionStore.saveSession(auth.userId, auth.username, auth.token, cleanUrl)
                val updated = sessionStore.current()
                // Run initial sync before deciding whether this is a first-run user (fixes finding #10).
                val initialSync = withContext(Dispatchers.IO) {
                    runCatching { core.syncWithServer(cleanUrl, auth.token) }
                }
                val needsSetup = refreshAll(_state.value.todayIso, false, auth.token)
                _state.update {
                    it.copy(
                        authLoading = false,
                        session = updated,
                        syncStatusMessage = if (initialSync.isSuccess) "Up to date" else "Not synced yet",
                        destination = if (needsSetup && initialSync.isSuccess) {
                            SisaDestination.SETTINGS
                        } else {
                            SisaDestination.HOME
                        },
                    )
                }
                checkVoiceModel()
                checkForUpdatesOnLaunch()
            }.onFailure { err ->
                _state.update {
                    it.copy(
                        authLoading = false,
                        authError = err.message ?: "Sign in failed",
                    )
                }
            }
        }
    }

    fun continueOffline() {
        viewModelScope.launch {
            sessionStore.enableOfflineLocal("local")
            val stored = sessionStore.current()
            withContext(Dispatchers.IO) { core.ensureUser("local", "local") }
            val needsSetup = refreshAll(_state.value.todayIso, true, null)
            _state.update {
                it.copy(
                    session = stored,
                    authError = null,
                    destination = if (needsSetup) SisaDestination.SETTINGS else SisaDestination.HOME,
                )
            }
            checkVoiceModel()
        }
    }

    fun signOut() {
        syncDelayJob?.cancel()
        syncJob?.cancel()
        syncAgainPending = false
        parseJob?.cancel()
        historyJob?.cancel()
        monthJob?.cancel()
        toastTimerJob?.cancel()
        cancelListening()
        viewModelScope.launch {
            val s = _state.value.session
            withContext(Dispatchers.IO) {
                // Remove cached exported CSV/XLSX files belonging to the signed-out user.
                File(app.cacheDir, "exports").deleteRecursively()
                runCatching {
                    // Always clear local data on sign-out, including offline mode (fixes finding #9).
                    core.signOut(s.serverUrl, s.token.orEmpty())
                }
            }
            sessionStore.clearSession()
            val refreshed = sessionStore.current()
            _state.update {
                SisaUiState(
                    ready = true,
                    session = refreshed,
                    todayIso = it.todayIso,
                    dateTitle = it.dateTitle,
                    destination = SisaDestination.LOGIN,
                )
            }
        }
    }

    fun onResume() {
        if (!_state.value.ready) return
        viewModelScope.launch {
            val freshToday = withContext(Dispatchers.IO) { currentJakartaDate() }
            if (freshToday != _state.value.todayIso) {
                _state.update { it.copy(todayIso = freshToday, dateTitle = formatDateTitle(freshToday)) }
                refreshAll(freshToday, _state.value.session.offlineMode, _state.value.session.token)
            }
        }
    }

    fun navigate(dest: SisaDestination) {
        parseJob?.cancel()
        cancelListening()
        clearToastAndPicker()
        _state.update {
            it.copy(
                destination = dest,
                isTyping = false,
                inputText = "",
                parsedPreview = null,
                previewBudget = null,
                editingEntry = null,
            )
        }
        viewModelScope.launch {
            refreshForDestination(dest, _state.value.todayIso)
        }
    }

    /** Opens Month on the current period, loaded first so a previously viewed month never flashes. */
    fun openMonth() {
        monthJob?.cancel()
        monthJob = viewModelScope.launch {
            loadMonth(null)
            navigate(SisaDestination.MONTH)
        }
    }

    fun showPeriod(period: Period) {
        monthJob?.cancel()
        monthJob = viewModelScope.launch { loadMonth(period) }
    }

    private suspend fun loadMonth(period: Period?) {
        val todayIso = _state.value.todayIso
        val (report, months) = withContext(Dispatchers.IO) {
            core.spendingReport(period, todayIso) to core.monthsWithEntries(todayIso)
        }
        _state.update { it.copy(report = report, reportPeriod = period, entryMonths = months) }
    }

    /** Opens History on exactly the days and category behind one row of the Month report. */
    fun openMonthCategory(categoryId: String) {
        val report = _state.value.report ?: return
        _state.update { it.copy(historyQuery = "", historyGroupByDay = true, historyReport = report) }
        applyHistoryFilters(HistoryPeriodFilter.REPORT, null, null, categoryId)
        navigate(SisaDestination.HISTORY)
    }

    fun openAllHistory() {
        onClearHistoryFilters(clearQuery = true)
        navigate(SisaDestination.HISTORY)
    }

    fun onBack(): Boolean {
        val st = _state.value
        if (st.editingEntry != null) {
            closeEdit()
            return true
        }
        if (st.pickingCategory) {
            dismissPicker()
            return true
        }
        if (st.isListening) {
            cancelListening()
            return true
        }
        if (st.isTyping) {
            parseJob?.cancel()
            _state.update {
                it.copy(isTyping = false, inputText = "", parsedPreview = null, previewBudget = null)
            }
            return true
        }
        return when (st.destination) {
            SisaDestination.HISTORY -> {
                navigate(SisaDestination.MONTH)
                true
            }
            SisaDestination.MONTH, SisaDestination.SETTINGS -> {
                navigate(SisaDestination.HOME)
                true
            }
            else -> false
        }
    }

    fun onInputChange(text: String) {
        val todayIso = _state.value.todayIso
        // Update text synchronously and cancel stale parse jobs so fast typing never drops chars (finding #7).
        _state.update {
            it.copy(
                inputText = text,
                isTyping = true,
                toast = null,
                pickingCategory = false,
                voiceFeedback = it.voiceFeedback.copy(failed = false),
            )
        }
        parseJob?.cancel()
        if (text.isEmpty()) {
            _state.update { it.copy(parsedPreview = null, previewBudget = null) }
            return
        }
        parseJob = viewModelScope.launch {
            val preview = withContext(Dispatchers.IO) {
                core.previewInputAndBudget(text, todayIso)
            }
            _state.update {
                if (it.inputText == text) {
                    it.copy(parsedPreview = preview.parsed, previewBudget = preview.budget)
                } else {
                    it
                }
            }
        }
    }

    fun onInputFocusChange(focused: Boolean) {
        _state.update { st ->
            if (focused) {
                st.copy(
                    isTyping = true,
                    toast = null,
                    pickingCategory = false,
                    voiceFeedback = st.voiceFeedback.copy(failed = false),
                )
            } else if (st.inputText.isEmpty()) {
                st.copy(isTyping = false, parsedPreview = null)
            } else {
                st
            }
        }
    }

    fun submitTyped() {
        val st = _state.value
        val text = st.inputText.trim()
        if (text.isEmpty()) return
        parseJob?.cancel()
        val cachedParsed = st.parsedPreview?.takeIf { it.hasAnyAmount }
        val previousHome = st.home
        val optimisticBudget = st.previewBudget

        if (cachedParsed != null) {
            // Collapse blur & input card synchronously on frame 1 so the keyboard + overlay close in lockstep.
            _state.update {
                it.copy(
                    home = if (optimisticBudget != null && previousHome != null) {
                        previousHome.copy(budget = optimisticBudget)
                    } else {
                        it.home
                    },
                    inputText = "",
                    isTyping = false,
                    parsedPreview = null,
                    previewBudget = null,
                    voiceFeedback = VoiceStateController.onSuccess(it.voiceFeedback),
                )
            }
        }

        viewModelScope.launch {
            val parsed = cachedParsed ?: withContext(Dispatchers.IO) { core.parseLine(text, st.todayIso) }
            if (!parsed.hasAnyAmount) {
                _state.update { it.copy(parsedPreview = parsed) }
                return@launch
            }
            if (cachedParsed == null) {
                _state.update {
                    it.copy(
                        inputText = "",
                        isTyping = false,
                        parsedPreview = null,
                        previewBudget = null,
                        voiceFeedback = VoiceStateController.onSuccess(it.voiceFeedback),
                    )
                }
            }
            val saveResult = withContext(Dispatchers.IO) {
                runCatching {
                    var lastSaved: Entry? = null
                    for (item in parsed.items) {
                        lastSaved = core.addEntry(
                            name = item.name,
                            amount = item.amount,
                            categoryId = item.categoryId,
                            spentOn = item.spentOn,
                            source = "text",
                        )
                    }
                    core.recordInputEvent("text", "saved", 0L)
                    lastSaved to core.homeSnapshot(st.todayIso, 0L)
                }
            }
            saveResult.onSuccess { (lastSaved, homeSnap) ->
                _state.update { it.copy(home = homeSnap) }
                lastSaved?.let { saved -> showToast(saved, false) }
                triggerHaptic(HapticKind.SAVED)
                triggerBackgroundSync(delayMs = 800L)
            }.onFailure {
                _state.update { it.copy(home = previousHome ?: it.home, inputText = text, isTyping = true) }
                triggerHaptic(HapticKind.FAILED)
            }
        }
    }

    fun saveRepeatChip(chip: RepeatChip) {
        val st = _state.value
        parseJob?.cancel()
        // Dismiss overlay immediately on tap before IO save completes.
        _state.update {
            it.copy(
                isTyping = false,
                inputText = "",
                parsedPreview = null,
                previewBudget = null,
            )
        }
        viewModelScope.launch {
            val saveResult = withContext(Dispatchers.IO) {
                runCatching {
                    val entry = core.addEntry(
                        name = chip.name,
                        amount = chip.amount,
                        categoryId = chip.categoryId,
                        spentOn = st.todayIso,
                        source = "repeat",
                    )
                    core.recordInputEvent("repeat", "saved", 0L)
                    entry to core.homeSnapshot(st.todayIso, 0L)
                }
            }
            saveResult.onSuccess { (saved, homeSnap) ->
                _state.update { it.copy(home = homeSnap) }
                showToast(saved, false)
                triggerHaptic(HapticKind.SAVED)
                triggerBackgroundSync(delayMs = 800L)
            }.onFailure {
                triggerHaptic(HapticKind.FAILED)
            }
        }
    }

    fun handleSpeakShortcut() {
        if (!_state.value.ready || _state.value.destination == SisaDestination.LOGIN) {
            pendingSpeakShortcut = true
            return
        }
        _state.update {
            it.copy(
                destination = SisaDestination.HOME,
                isTyping = false,
                toast = null,
                pickingCategory = false,
            )
        }
        requestSpeak()
    }

    fun requestSpeak() {
        if (_state.value.isListening) {
            voice.stopListening()
            return
        }
        _state.update { it.copy(needsMicPermission = true) }
    }

    fun onMicPermissionResult(granted: Boolean) {
        _state.update { it.copy(needsMicPermission = false) }
        if (!granted) {
            _state.update {
                it.copy(voiceFeedback = VoiceStateController.onError(it.voiceFeedback, VoiceErrorKind.PERMISSION_DENIED))
            }
            triggerHaptic(HapticKind.FAILED)
            return
        }
        _state.update {
            it.copy(voiceFeedback = it.voiceFeedback.copy(permissionDenied = false))
        }
        startVoiceSession()
    }

    private fun startVoiceSession() {
        voiceStartedAtMs = System.currentTimeMillis()
        viewModelScope.launch {
            val bias = withContext(Dispatchers.IO) { core.voiceBiasingStrings() }
            _state.update {
                it.copy(
                    isListening = true,
                    isTyping = false,
                    partialTranscript = "",
                    toast = null,
                    pickingCategory = false,
                    voiceFeedback = it.voiceFeedback.copy(failed = false),
                )
            }
            voice.startListening(bias) { event ->
                handleVoiceEvent(event)
            }
        }
    }

    private fun handleVoiceEvent(event: VoiceEvent) {
        when (event) {
            VoiceEvent.Ready -> triggerHaptic(HapticKind.READY)
            is VoiceEvent.Partial -> _state.update { it.copy(partialTranscript = event.text) }
            is VoiceEvent.Results -> {
                val elapsed = (System.currentTimeMillis() - voiceStartedAtMs).coerceAtLeast(0L)
                val st = _state.value
                viewModelScope.launch {
                    val eval = withContext(Dispatchers.IO) {
                        core.evaluateVoice(
                            candidates = event.candidates,
                            todayIso = st.todayIso,
                            askBeforeSaving = st.session.askBeforeSavingVoice,
                        )
                    }
                    if (eval.autoSave && eval.parsed.items.size == 1) {
                        val item = eval.parsed.items.first()
                        val saved = withContext(Dispatchers.IO) {
                            val e = core.addEntry(
                                name = item.name,
                                amount = item.amount,
                                categoryId = item.categoryId,
                                spentOn = item.spentOn,
                                source = "voice",
                            )
                            core.recordInputEvent("voice", "saved", elapsed)
                            e
                        }
                        refreshAfterMutation(st.todayIso)
                        showToast(saved, false)
                        triggerHaptic(HapticKind.SAVED)
                        _state.update {
                            it.copy(
                                isListening = false,
                                partialTranscript = "",
                                inputText = "",
                                previewBudget = null,
                                voiceFeedback = VoiceStateController.onSuccess(it.voiceFeedback),
                            )
                        }
                        triggerBackgroundSync()
                    } else {
                        val preview = withContext(Dispatchers.IO) {
                            core.recordInputEvent("voice", "review", elapsed)
                            core.previewInputAndBudget(eval.normalizedText, st.todayIso)
                        }
                        _state.update {
                            it.copy(
                                isListening = false,
                                isTyping = true,
                                partialTranscript = "",
                                inputText = eval.normalizedText,
                                parsedPreview = eval.parsed,
                                previewBudget = preview.budget,
                                voiceFeedback = it.voiceFeedback.copy(
                                    placeholder = VoiceStateController.onReasonFallback(eval.reason),
                                    failed = eval.reason == "no_amount",
                                ),
                            )
                        }
                    }
                }
            }
            is VoiceEvent.Error -> {
                val elapsed = (System.currentTimeMillis() - voiceStartedAtMs).coerceAtLeast(0L)
                if (event.kind != VoiceErrorKind.CANCELLED) {
                    viewModelScope.launch(Dispatchers.IO) {
                        core.recordInputEvent("voice", "failed", elapsed)
                    }
                    triggerHaptic(HapticKind.FAILED)
                }
                _state.update {
                    it.copy(
                        isListening = false,
                        partialTranscript = "",
                        voiceFeedback = VoiceStateController.onError(it.voiceFeedback, event.kind),
                    )
                }
            }
            is VoiceEvent.ModelStatus -> _state.update {
                it.copy(
                    voiceModelStatus = event.status,
                    voiceFeedback = VoiceStateController.onModelStatus(it.voiceFeedback, event.status),
                )
            }
        }
    }

    fun cancelListening() {
        if (_state.value.isListening) {
            voice.cancel()
        }
    }

    fun checkVoiceModel() {
        voice.checkIndonesianSupport { status ->
            _state.update {
                it.copy(
                    voiceModelStatus = status,
                    voiceFeedback = VoiceStateController.onModelStatus(it.voiceFeedback, status),
                )
            }
        }
    }

    fun downloadVoiceModel() {
        _state.update { it.copy(voiceModelStatus = VoiceModelStatus.PENDING_DOWNLOAD) }
        voice.downloadIndonesianModel { status ->
            _state.update {
                it.copy(
                    voiceModelStatus = status,
                    voiceFeedback = VoiceStateController.onModelStatus(it.voiceFeedback, status),
                )
            }
        }
    }

    fun onToastTap() {
        val toast = _state.value.toast ?: return
        if (!toast.isDeleted) {
            _state.update { it.copy(pickingCategory = !it.pickingCategory) }
        }
    }

    fun dismissPicker() {
        _state.update { it.copy(pickingCategory = false) }
        scheduleToastDismiss()
    }

    fun pickCategory(categoryId: String) {
        val toast = _state.value.toast ?: return
        viewModelScope.launch {
            val updated = withContext(Dispatchers.IO) {
                val e = core.setEntryCategory(toast.entry.id, categoryId)
                if (e.source == "voice") {
                    core.recordInputEvent("voice", "edit", 0L)
                }
                e
            }
            refreshAfterMutation(_state.value.todayIso)
            _state.update { it.copy(pickingCategory = false, toast = ToastState(updated, false)) }
            scheduleToastDismiss()
            triggerBackgroundSync()
        }
    }

    fun undoToast() {
        val toast = _state.value.toast ?: return
        toastTimerJob?.cancel()
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                if (toast.isDeleted) {
                    core.restoreEntry(toast.entry.id)
                } else {
                    core.deleteEntry(toast.entry.id)
                    if (toast.entry.source == "voice") {
                        core.recordInputEvent("voice", "undo", 0L)
                    }
                }
            }
            refreshAfterMutation(_state.value.todayIso)
            _state.update { it.copy(toast = null, pickingCategory = false) }
            triggerBackgroundSync()
        }
    }

    fun onHistoryQueryChange(q: String) {
        _state.update { it.copy(historyQuery = q) }
        historyJob?.cancel()
        historyJob = viewModelScope.launch {
            delay(120L)
            refreshHistory()
        }
    }

    fun applyHistoryFilters(
        period: HistoryPeriodFilter,
        customFrom: String?,
        customTo: String?,
        categoryId: String?,
    ) {
        val normFrom = if (period == HistoryPeriodFilter.CUSTOM) customFrom else null
        val normTo = if (period == HistoryPeriodFilter.CUSTOM) (customTo ?: customFrom) else null
        _state.update {
            it.copy(
                historyPeriod = period,
                historyCustomFrom = normFrom,
                historyCustomTo = normTo,
                historyReport = if (period == HistoryPeriodFilter.REPORT) it.historyReport else null,
                historyCategoryId = categoryId,
            )
        }
        historyJob?.cancel()
        historyJob = viewModelScope.launch {
            refreshHistory()
        }
    }

    fun onClearHistoryFilters(clearQuery: Boolean = false) {
        val nextQuery = if (clearQuery) "" else _state.value.historyQuery
        _state.update {
            it.copy(
                historyQuery = nextQuery,
                historyPeriod = HistoryPeriodFilter.ALL_TIME,
                historyCustomFrom = null,
                historyCustomTo = null,
                historyReport = null,
                historyCategoryId = null,
            )
        }
        historyJob?.cancel()
        historyJob = viewModelScope.launch {
            refreshHistory()
        }
    }

    fun onHistoryGroupChange(byDay: Boolean) {
        _state.update { it.copy(historyGroupByDay = byDay) }
    }

    fun onHistoryNameClick(name: String) {
        _state.update { it.copy(historyQuery = name, historyGroupByDay = true) }
        historyJob?.cancel()
        historyJob = viewModelScope.launch { refreshHistory() }
    }

    fun openEdit(entry: Entry) {
        _state.update { it.copy(editingEntry = entry, toast = null, pickingCategory = false) }
    }

    fun closeEdit() {
        _state.update { it.copy(editingEntry = null) }
    }

    fun saveEdit(name: String, amount: Long, categoryId: String?, spentOn: String) {
        val entry = _state.value.editingEntry ?: return
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                core.updateEntry(entry.id, name, amount, categoryId, spentOn, learnRule = true)
            }
            refreshAfterMutation(_state.value.todayIso)
            _state.update { it.copy(editingEntry = null) }
            triggerBackgroundSync()
        }
    }

    fun deleteEditing() {
        val entry = _state.value.editingEntry ?: return
        viewModelScope.launch {
            val deleted = withContext(Dispatchers.IO) { core.deleteEntry(entry.id) }
            refreshAfterMutation(_state.value.todayIso)
            _state.update { it.copy(editingEntry = null) }
            showToast(deleted, isDeleted = true)
            triggerBackgroundSync()
        }
    }

    fun updateBudgetSettings(cap: Long?, bufferPercent: Int, startDay: Int) {
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                core.updateSettings(cap, bufferPercent, startDay, _state.value.todayIso)
            }
            refreshSettingsAndBudget(_state.value.todayIso)
            triggerBackgroundSync()
        }
    }

    fun saveRecurringRule(id: String?, name: String, amount: Long, dayOfMonth: Int, isActive: Boolean) {
        viewModelScope.launch {
            val saved = withContext(Dispatchers.IO) {
                runCatching {
                    core.saveRecurringRule(id, name, amount, dayOfMonth, "bills", isActive, _state.value.todayIso)
                }
            }
            refreshSettingsAndBudget(_state.value.todayIso)
            if (saved.isSuccess) {
                triggerBackgroundSync()
            }
        }
    }

    fun deleteRecurringRule(id: String) {
        viewModelScope.launch {
            val deleted = withContext(Dispatchers.IO) {
                runCatching { core.deleteRecurringRule(id, _state.value.todayIso) }
            }
            refreshSettingsAndBudget(_state.value.todayIso)
            if (deleted.isSuccess) {
                triggerBackgroundSync()
            }
        }
    }

    fun toggleAskBeforeSavingVoice(enabled: Boolean) {
        viewModelScope.launch {
            sessionStore.setAskBeforeSavingVoice(enabled)
            val updated = sessionStore.current()
            _state.update { it.copy(session = updated) }
        }
    }

    fun syncNow() {
        val s = _state.value.session
        if (s.offlineMode || s.token.isNullOrBlank() || s.serverUrl.isBlank()) return
        // Coalesce concurrent sync requests so rapid saves run sequentially instead of overlapping POSTs.
        if (syncJob?.isActive == true) {
            syncAgainPending = true
            return
        }
        syncJob = viewModelScope.launch {
            _state.update { it.copy(syncStatusMessage = "Syncing…") }
            val result = withContext(Dispatchers.IO) {
                runCatching { core.syncWithServer(s.serverUrl, s.token) }
            }
            var succeeded = false
            result.onSuccess { syncRes ->
                succeeded = true
                if (syncRes.pulled > 0L) {
                    refreshAll(_state.value.todayIso, s.offlineMode, s.token)
                } else {
                    refreshAfterMutation(_state.value.todayIso)
                }
                _state.update { it.copy(syncStatusMessage = "Up to date") }
            }.onFailure { err ->
                val msg = if (err.message?.contains("Session expired", ignoreCase = true) == true ||
                    err is uniffi.sisa_core.SisaException.Unauthorized
                ) {
                    "Session expired — sign in again"
                } else {
                    "Not synced yet"
                }
                _state.update { st -> st.copy(syncStatusMessage = msg) }
            }
            if (syncAgainPending) {
                syncAgainPending = false
                if (succeeded) {
                    syncJob = null
                    syncNow()
                }
            }
        }
    }

    fun checkForUpdates() {
        viewModelScope.launch { runUpdateCheck(manual = true) }
    }

    private fun checkForUpdatesOnLaunch() {
        viewModelScope.launch {
            val prefs = sessionStore.updatePrefs()
            if (shouldAutoCheck(prefs.lastCheckedAtMs, System.currentTimeMillis())) {
                runUpdateCheck(manual = false)
            }
        }
    }

    private suspend fun runUpdateCheck(manual: Boolean) {
        val session = _state.value.session
        if (session.serverUrl.isBlank() || session.offlineMode) return
        val info = withContext(Dispatchers.IO) {
            runCatching { core.checkLatestRelease(session.serverUrl) }
        }.getOrNull()
        if (info == null) {
            if (manual) {
                _state.update { it.copy(updateStatusMessage = "Couldn't check updates right now") }
            }
            return
        }
        sessionStore.markUpdateChecked(System.currentTimeMillis())
        val newer = isUpdateAvailable(info.versionCode, BuildConfig.VERSION_CODE)
        val linked = isSafeDownloadUrl(info.downloadUrl)
        val skipped = sessionStore.updatePrefs().skippedCode
        val offer = if (newer && linked && shouldShowUpdateNotice(info.versionCode, skipped, manual)) {
            UpdateOffer(info.version, info.versionCode, info.notes, info.downloadUrl)
        } else {
            null
        }
        val message = when {
            newer && linked -> "Update available: ${info.version}"
            newer -> "Version ${info.version} is out, no download link yet"
            else -> "Up to date (${BuildConfig.VERSION_NAME})"
        }
        _state.update {
            it.copy(
                updateStatusMessage = message,
                updateAvailable = newer && linked,
                updateOffer = offer ?: it.updateOffer,
            )
        }
    }

    fun dismissUpdate() {
        val offer = _state.value.updateOffer ?: return
        _state.update { it.copy(updateOffer = null) }
        viewModelScope.launch { sessionStore.skipUpdate(offer.versionCode) }
    }

    fun startUpdate(): Intent? {
        val offer = _state.value.updateOffer ?: return null
        _state.update { it.copy(updateOffer = null) }
        return Intent(Intent.ACTION_VIEW, Uri.parse(offer.downloadUrl))
            .addCategory(Intent.CATEGORY_BROWSABLE)
    }

    fun exportCsvAsync(onReady: (Intent) -> Unit) {
        viewModelScope.launch {
            val intent = withContext(Dispatchers.IO) {
                runCatching { shareFile("sisa-export.csv", "text/csv", core.exportCsv().toByteArray()) }.getOrNull()
            }
            if (intent != null) onReady(intent)
        }
    }

    /** Filter behind what History shows now; the Excel export starts from it. */
    fun historyFilter(): EntryFilter = historyFilter(_state.value)

    fun loadEntryMonths() {
        viewModelScope.launch {
            val months = withContext(Dispatchers.IO) { core.monthsWithEntries(_state.value.todayIso) }
            _state.update { it.copy(entryMonths = months) }
        }
    }

    suspend fun exportPreview(filter: EntryFilter): ExportPreview =
        withContext(Dispatchers.IO) { core.exportPreview(filter, _state.value.todayIso) }

    /** Share intent for the finished workbook, or null when it could not be created. */
    suspend fun exportExcel(filter: EntryFilter, sheets: ExportSheets, title: String): Intent? =
        withContext(Dispatchers.IO) {
            runCatching {
                val slug = title.replace(Regex("[^A-Za-z0-9]+"), "-").trim('-').lowercase().ifEmpty { "export" }
                val name = "sisa-$slug.xlsx"
                shareFile(
                    name,
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                    core.exportXlsx(filter, sheets, _state.value.todayIso),
                )
            }.getOrNull()
        }

    private fun shareFile(name: String, mimeType: String, bytes: ByteArray): Intent {
        val dir = File(app.cacheDir, "exports").apply { mkdirs() }
        val cutoff = System.currentTimeMillis() - 3_600_000L
        dir.listFiles()?.forEach { old ->
            if (old.isFile && old.lastModified() < cutoff) old.delete()
        }
        val safeName = File(name).name
        val file = File(dir, safeName)
        require(file.canonicalPath.startsWith(dir.canonicalPath + File.separator)) { "Invalid export path" }
        file.writeBytes(bytes)
        val uri = FileProvider.getUriForFile(app, "${app.packageName}.fileprovider", file)
        return Intent(Intent.ACTION_SEND).apply {
            type = mimeType
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }

    private fun triggerBackgroundSync(delayMs: Long = 0L) {
        val s = _state.value.session
        if (s.offlineMode || s.token.isNullOrBlank() || s.serverUrl.isBlank()) return
        if (delayMs <= 0L) {
            syncNow()
            return
        }
        // Delay sync slightly after local save so OkHttp/state updates never stutter the closing animation.
        syncDelayJob?.cancel()
        syncDelayJob = viewModelScope.launch {
            delay(delayMs)
            syncNow()
        }
    }

    private suspend fun refreshForDestination(dest: SisaDestination, todayIso: String) {
        when (dest) {
            SisaDestination.HOME -> {
                val home = withContext(Dispatchers.IO) { core.homeSnapshot(todayIso, 0L) }
                _state.update { it.copy(home = home) }
            }
            SisaDestination.MONTH -> loadMonth(_state.value.reportPeriod)
            SisaDestination.HISTORY -> refreshHistory()
            SisaDestination.SETTINGS -> refreshSettingsAndBudget(todayIso)
            SisaDestination.LOGIN -> Unit
        }
    }

    private suspend fun refreshAfterMutation(todayIso: String) {
        val st = _state.value
        val dest = st.destination
        withContext(Dispatchers.IO) {
            val home = core.homeSnapshot(todayIso, 0L)
            val report = if (dest == SisaDestination.MONTH) core.spendingReport(st.reportPeriod, todayIso) else null
            val history = if (dest == SisaDestination.HISTORY) {
                core.historyFiltered(historyFilter(st), todayIso)
            } else {
                null
            }
            _state.update {
                it.copy(
                    home = home,
                    report = report ?: it.report,
                    historyDayGroups = history?.dayGroups ?: it.historyDayGroups,
                    historyNameGroups = history?.nameGroups ?: it.historyNameGroups,
                    historyTotalSpent = history?.totalSpent ?: it.historyTotalSpent,
                    historyEntryCount = history?.entryCount ?: it.historyEntryCount,
                )
            }
        }
    }

    private suspend fun refreshSettingsAndBudget(todayIso: String) {
        val (home, settings, rules) = withContext(Dispatchers.IO) {
            Triple(core.homeSnapshot(todayIso, 0L), core.getSettings(), core.listRecurringRules())
        }
        _state.update { it.copy(home = home, settings = settings, recurringRules = rules) }
    }

    private suspend fun refreshAll(todayIso: String, offline: Boolean, token: String?): Boolean {
        val st = _state.value
        return withContext(Dispatchers.IO) {
            val home = core.homeSnapshot(todayIso, 0L)
            val report = core.spendingReport(st.reportPeriod, todayIso)
            val settings = core.getSettings()
            val rules = core.listRecurringRules()
            val appliedFilter = historyFilter(st.copy(settings = settings, todayIso = todayIso))
            val history = core.historyFiltered(appliedFilter, todayIso)
            _state.update {
                val sameFilter = historyFilter(it.copy(settings = settings, todayIso = todayIso)) == appliedFilter
                it.copy(
                    home = home,
                    previewBudget = null,
                    report = report,
                    settings = settings,
                    recurringRules = rules,
                    historyDayGroups = if (sameFilter) history.dayGroups else it.historyDayGroups,
                    historyNameGroups = if (sameFilter) history.nameGroups else it.historyNameGroups,
                    historyTotalSpent = if (sameFilter) history.totalSpent else it.historyTotalSpent,
                    historyEntryCount = if (sameFilter) history.entryCount else it.historyEntryCount,
                    syncStatusMessage = if (offline || token.isNullOrBlank()) null else it.syncStatusMessage,
                )
            }
            !home.budget.hasCap && !home.hasEntries
        }
    }

    private suspend fun refreshHistory() {
        val st = _state.value
        val filter = historyFilter(st)
        val snap = withContext(Dispatchers.IO) { core.historyFiltered(filter, st.todayIso) }
        _state.update {
            if (historyFilter(it) == filter) {
                it.copy(
                    historyDayGroups = snap.dayGroups,
                    historyNameGroups = snap.nameGroups,
                    historyTotalSpent = snap.totalSpent,
                    historyEntryCount = snap.entryCount,
                )
            } else {
                it
            }
        }
    }

    private fun historyFilter(st: SisaUiState): EntryFilter {
        val today = runCatching { LocalDate.parse(st.todayIso) }
            .getOrDefault(LocalDate.now(SisaDateFormats.jakartaZone))
        val startDay = st.settings?.periodStartDay ?: 1
        val thisCycle = sisaCycleBounds(today, startDay)
        fun dates(from: String?, to: String?) = Period(months = emptyList(), dateFrom = from, dateTo = to)
        val period = when (st.historyPeriod) {
            HistoryPeriodFilter.ALL_TIME -> dates(null, null)
            HistoryPeriodFilter.THIS_CYCLE -> dates(thisCycle.first.toString(), thisCycle.second.toString())
            HistoryPeriodFilter.LAST_CYCLE -> {
                val (from, to) = sisaCycleBounds(thisCycle.first.minusDays(1), startDay)
                dates(from.toString(), to.toString())
            }
            HistoryPeriodFilter.CUSTOM -> dates(st.historyCustomFrom, st.historyCustomTo ?: st.historyCustomFrom)
            HistoryPeriodFilter.REPORT -> st.historyReport?.period ?: dates(null, null)
        }
        return EntryFilter(
            query = st.historyQuery,
            period = period,
            categoryIds = listOfNotNull(st.historyCategoryId),
            minAmount = null,
            maxAmount = null,
            skipFixedBills = false,
            skipUncounted = false,
        )
    }

    private fun showToast(entry: Entry, isDeleted: Boolean) {
        _state.update { it.copy(toast = ToastState(entry, isDeleted), pickingCategory = false) }
        scheduleToastDismiss()
    }

    private fun scheduleToastDismiss() {
        toastTimerJob?.cancel()
        toastTimerJob = viewModelScope.launch {
            delay(6_000L)
            if (!_state.value.pickingCategory) {
                _state.update { it.copy(toast = null) }
            }
        }
    }

    private fun clearToastAndPicker() {
        toastTimerJob?.cancel()
        _state.update { it.copy(toast = null, pickingCategory = false) }
    }

    private fun triggerHaptic(kind: HapticKind) {
        _state.update { it.copy(hapticKind = kind, hapticEventId = it.hapticEventId + 1L) }
    }

    private fun formatDateTitle(iso: String): String =
        runCatching { LocalDate.parse(iso).format(SisaDateFormats.titleFormatter) }.getOrDefault(iso)

    override fun onCleared() {
        super.onCleared()
        voice.destroy()
    }
}
