package io.github.danielesc0911.lemusync

import android.content.Context
import android.net.Uri
import android.util.Log
import java.util.concurrent.atomic.AtomicBoolean
import uniffi.lemusync.hostStart

/**
 * Starts the engine host once per process. `hostStart` keeps the foreign objects for the whole
 * process lifetime and ignores a second call, so they hold the application context only
 * (never an Activity) and a recreated Activity does not start again.
 */
object HostStarter {
    private val started = AtomicBoolean(false)

    fun start(context: Context) {
        if (!started.compareAndSet(false, true)) return
        val app = context.applicationContext
        Thread {
            try {
                val trees = TreePicker.liveTrees(app).mapNotNull { (emulator, uri) ->
                    runCatching { emulator to (SafTree(app, Uri.parse(uri)) as uniffi.lemusync.ForeignTree) }
                        .getOrNull()
                }.toMap()
                hostStart(app.filesDir.absolutePath, KeystoreSecrets(app), trees)
            } catch (e: Throwable) {
                started.set(false)
                Log.w("LemuSync", "host start failed: ${e.javaClass.simpleName}")
            }
        }.start()
    }
}
