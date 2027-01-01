package app.sisa.tracker

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.HapticFeedbackConstants
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.content.ContextCompat
import app.sisa.tracker.ui.screens.EditEntrySheet
import app.sisa.tracker.ui.screens.HistoryScreen
import app.sisa.tracker.ui.screens.HomeScreen
import app.sisa.tracker.ui.screens.LoginScreen
import app.sisa.tracker.ui.screens.MonthScreen
import app.sisa.tracker.ui.screens.SettingsScreen
import app.sisa.tracker.ui.screens.UpdateSheet
import app.sisa.tracker.ui.theme.SisaTheme
import app.sisa.tracker.ui.theme.SisaThemeTokens

class MainActivity : ComponentActivity() {
    private val viewModel: MainViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (!viewModel.onBack()) {
                        isEnabled = false
                        onBackPressedDispatcher.onBackPressed()
                        isEnabled = true
                    }
                }
            },
        )

        handleShortcutIntent(intent)

        setContent {
            SisaTheme {
                SisaAppRoot(viewModel = viewModel)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleShortcutIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        viewModel.onResume()
    }

    override fun onPause() {
        super.onPause()
        // PRD Section 5.6: call or app switch cancels listening cleanly, saving nothing.
        viewModel.cancelListening()
    }

    private fun handleShortcutIntent(intent: Intent?) {
        if (intent?.action == ACTION_SPEAK) {
            viewModel.handleSpeakShortcut()
        }
    }

    companion object {
        const val ACTION_SPEAK = "app.sisa.tracker.ACTION_SPEAK"
    }
}

@Composable
private fun SisaAppRoot(viewModel: MainViewModel) {
    val state by viewModel.state.collectAsState()
    val context = LocalContext.current
    val view = LocalView.current
    val colors = SisaThemeTokens.colors

    val micLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (!granted && context is ComponentActivity &&
            !context.shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO) &&
            state.voiceFeedback.permissionDenied
        ) {
            // Permanently denied: open app settings so user can re-enable mic (PRD 5.6).
            val settingsIntent = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.fromParts("package", context.packageName, null),
            )
            context.startActivity(settingsIntent)
        }
        viewModel.onMicPermissionResult(granted)
    }

    LaunchedEffect(state.needsMicPermission) {
        if (state.needsMicPermission) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.RECORD_AUDIO,
            ) == PackageManager.PERMISSION_GRANTED
            if (granted) {
                viewModel.onMicPermissionResult(true)
            } else {
                micLauncher.launch(Manifest.permission.RECORD_AUDIO)
            }
        }
    }

    LaunchedEffect(state.hapticEventId) {
        when (state.hapticKind) {
            HapticKind.READY -> view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            HapticKind.SAVED -> view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
            HapticKind.FAILED -> view.performHapticFeedback(HapticFeedbackConstants.REJECT)
            HapticKind.NONE -> Unit
        }
    }

    if (!state.ready) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(colors.paper),
        )
        return
    }

    when (state.destination) {
        SisaDestination.LOGIN -> LoginScreen(
            initialServerUrl = state.session.serverUrl,
            isLoading = state.authLoading,
            errorMessage = state.authError,
            onSignIn = viewModel::signIn,
            onContinueOffline = viewModel::continueOffline,
        )
        SisaDestination.HOME -> {
            val home = state.home ?: return
            HomeScreen(
                dateTitle = state.dateTitle,
                home = home,
                previewBudget = state.previewBudget ?: home.budget,
                parsedPreview = state.parsedPreview,
                inputText = state.inputText,
                isTyping = state.isTyping,
                isListening = state.isListening,
                partialTranscript = state.partialTranscript,
                voiceFeedback = state.voiceFeedback,
                toast = state.toast,
                pickingCategory = state.pickingCategory,
                onInputTextChange = viewModel::onInputChange,
                onFocusChange = viewModel::onInputFocusChange,
                onSubmit = viewModel::submitTyped,
                onMicOrStopClick = viewModel::requestSpeak,
                onCancelListening = viewModel::cancelListening,
                onRepeatChipClick = viewModel::saveRepeatChip,
                onOpenSettings = { viewModel.navigate(SisaDestination.SETTINGS) },
                onOpenMonth = viewModel::openMonth,
                onToastTap = viewModel::onToastTap,
                onUndo = viewModel::undoToast,
                onPickCategory = viewModel::pickCategory,
                onDismissPicker = viewModel::dismissPicker,
                onDownloadVoiceModel = viewModel::downloadVoiceModel,
            )
        }
        SisaDestination.MONTH -> {
            val report = state.report ?: return
            MonthScreen(
                report = report,
                entryMonths = state.entryMonths,
                todayIso = state.todayIso,
                onBack = { viewModel.navigate(SisaDestination.HOME) },
                onShowPeriod = viewModel::showPeriod,
                onOpenCategory = viewModel::openMonthCategory,
                onOpenHistory = viewModel::openAllHistory,
            )
        }
        SisaDestination.HISTORY -> HistoryScreen(
            query = state.historyQuery,
            periodFilter = state.historyPeriod,
            customFrom = state.historyCustomFrom,
            customTo = state.historyCustomTo,
            reportTitle = state.historyReport?.title,
            selectedCategoryId = state.historyCategoryId,
            periodStartDay = state.settings?.periodStartDay ?: 1,
            todayIso = state.todayIso,
            groupByDay = state.historyGroupByDay,
            dayGroups = state.historyDayGroups,
            nameGroups = state.historyNameGroups,
            totalSpent = state.historyTotalSpent,
            entryCount = state.historyEntryCount,
            toast = state.toast,
            entryMonths = state.entryMonths,
            exportFilter = viewModel::historyFilter,
            onOpenExport = viewModel::loadEntryMonths,
            exportPreview = viewModel::exportPreview,
            exportExcel = { filter, sheets, title ->
                viewModel.exportExcel(filter, sheets, title)
                    ?.let { context.startActivity(Intent.createChooser(it, "Export to Excel")) } != null
            },
            onBack = { viewModel.navigate(SisaDestination.MONTH) },
            onQueryChange = viewModel::onHistoryQueryChange,
            onApplyFilters = viewModel::applyHistoryFilters,
            onResetAllFilters = { viewModel.onClearHistoryFilters(clearQuery = true) },
            onGroupChange = viewModel::onHistoryGroupChange,
            onNameClick = viewModel::onHistoryNameClick,
            onEditEntry = viewModel::openEdit,
            onUndo = viewModel::undoToast,
        )
        SisaDestination.SETTINGS -> {
            val settings = state.settings ?: return
            val budget = state.home?.budget ?: return
            SettingsScreen(
                settings = settings,
                budget = budget,
                recurringRules = state.recurringRules,
                askBeforeSavingVoice = state.session.askBeforeSavingVoice,
                voiceModelStatus = state.voiceModelStatus,
                pendingSyncCount = state.home?.pendingSyncCount ?: 0L,
                syncStatusMessage = state.syncStatusMessage,
                updateStatusMessage = state.updateStatusMessage,
                updateAvailable = state.updateAvailable,
                offlineMode = state.session.offlineMode,
                onBack = { viewModel.navigate(SisaDestination.HOME) },
                onUpdateBudget = viewModel::updateBudgetSettings,
                onSaveRecurringRule = viewModel::saveRecurringRule,
                onDeleteRecurringRule = viewModel::deleteRecurringRule,
                onToggleAskBeforeSaving = viewModel::toggleAskBeforeSavingVoice,
                onDownloadVoiceModel = viewModel::downloadVoiceModel,
                onSyncNow = viewModel::syncNow,
                onExportCsv = {
                    viewModel.exportCsvAsync { share ->
                        context.startActivity(Intent.createChooser(share, "Export CSV"))
                    }
                },
                onCheckUpdates = viewModel::checkForUpdates,
                onSignOut = viewModel::signOut,
            )
        }
    }

    state.updateOffer?.let { offer ->
        UpdateSheet(
            offer = offer,
            installedVersion = BuildConfig.VERSION_NAME,
            onUpdate = {
                viewModel.startUpdate()?.let { intent ->
                    runCatching { context.startActivity(intent) }
                }
            },
            onLater = viewModel::dismissUpdate,
        )
    }

    state.editingEntry?.let { entry ->
        EditEntrySheet(
            entry = entry,
            todayIso = state.todayIso,
            onDismiss = viewModel::closeEdit,
            onSave = viewModel::saveEdit,
            onDelete = viewModel::deleteEditing,
        )
    }
}
