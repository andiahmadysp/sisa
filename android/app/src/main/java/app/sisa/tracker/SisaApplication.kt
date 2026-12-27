package app.sisa.tracker

import android.app.Application
import app.sisa.tracker.data.SessionStore
import java.io.File
import uniffi.sisa_core.SisaCore

class SisaApplication : Application() {
    lateinit var core: SisaCore
        private set

    lateinit var sessionStore: SessionStore
        private set

    override fun onCreate() {
        super.onCreate()
        val dbFile = File(filesDir, "sisa.db")
        core = SisaCore.open(dbFile.absolutePath)
        sessionStore = SessionStore(this)
    }
}
