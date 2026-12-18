package io.github.danielesc0911.lemusync

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import uniffi.lemusync.HostException
import uniffi.lemusync.hostAddTree

/**
 * `lemusync/folders`: `pickTree(emulator)` and `hasTree(emulator)`. The emulator to URI map in
 * SharedPreferences is the only copy; Rust never reads it. Create it in `onCreate`, before the
 * activity is started (the Activity Result API requires it), and call [save] from
 * `onSaveInstanceState`: a result that arrives after the Activity was recreated still completes
 * the grant (the Dart future may be gone, so there is then no reply).
 */
class TreePicker(private val activity: ComponentActivity, saved: Bundle?) {
    private var pendingEmulator: String? = saved?.getString(STATE_KEY)
    private var pendingResult: MethodChannel.Result? = null

    private val launcher: ActivityResultLauncher<Uri?> =
        activity.registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            val emulator = pendingEmulator ?: return@registerForActivityResult
            val result = pendingResult
            pendingEmulator = null
            pendingResult = null
            Thread {
                val ok = finish(emulator, uri)
                if (result != null) runCatching { activity.runOnUiThread { result.success(ok) } }
            }.start()
        }

    fun save(out: Bundle) {
        pendingEmulator?.let { out.putString(STATE_KEY, it) }
    }

    fun register(messenger: BinaryMessenger) {
        MethodChannel(messenger, "lemusync/folders").setMethodCallHandler { call, result ->
            val emulator = Limits.emulatorArg(call.arguments)
            if (emulator.isNullOrEmpty() || !Names.isSafeComponent(emulator)) {
                result.success(false)
                return@setMethodCallHandler
            }
            when (call.method) {
                "pickTree" ->
                    if (pendingEmulator != null) {
                        result.success(false)
                    } else {
                        pendingEmulator = emulator
                        pendingResult = result
                        try {
                            launcher.launch(null)
                        } catch (e: Throwable) {
                            Log.w(TAG, "pickTree launch failed: ${e.javaClass.simpleName}")
                            pendingEmulator = null
                            pendingResult = null
                            result.success(false)
                        }
                    }
                "hasTree" -> result.success(liveTrees(activity).containsKey(emulator))
                else -> result.notImplemented()
            }
        }
    }

    private fun prefs() = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun release(uri: String) {
        val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        runCatching { activity.contentResolver.releasePersistableUriPermission(Uri.parse(uri), flags) }
    }

    /** Registers the tree with the host; retries once after 1 s if the host is still starting. */
    private fun addTree(emulator: String, uri: Uri): Boolean {
        repeat(2) { attempt ->
            try {
                hostAddTree(emulator, SafTree(activity.applicationContext, uri))
                return true
            } catch (e: HostException.Config) {
                if (attempt == 0) Thread.sleep(RETRY_MS)
            } catch (e: Throwable) {
                Log.w(TAG, "hostAddTree failed: ${e.javaClass.simpleName}")
                return false
            }
        }
        return false
    }

    /** Order: take the grant, store (commit), register; undo the store and the grant on failure. */
    private fun finish(emulator: String, uri: Uri?): Boolean {
        if (uri == null) return false
        val key = TreeStore.key(emulator)
        val old = prefs().getString(key, null)
        val new = uri.toString()
        try {
            val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
            activity.contentResolver.takePersistableUriPermission(uri, flags)
        } catch (e: Throwable) {
            Log.w(TAG, "pickTree grant failed: ${e.javaClass.simpleName}")
            return false
        }
        val stored = prefs().edit().putString(key, new).commit()
        if (!stored || !addTree(emulator, uri)) {
            // Put the previous entry back (or remove ours); the old tree stays registered.
            prefs().edit().apply { if (old != null) putString(key, old) else remove(key) }.commit()
            if (old != new) release(new)
            return false
        }
        if (old != null && old != new) release(old)
        return true
    }

    companion object {
        private const val TAG = "LemuSync"
        private const val PREFS = "lemusync_trees"
        private const val STATE_KEY = "lemusync.pendingEmulator"
        private const val RETRY_MS = 1000L

        fun trees(context: Context): Map<String, String> =
            TreeStore.decode(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).all)

        /** Stored trees whose URI still holds a persisted read+write grant; a revoked one is logged and skipped. */
        fun liveTrees(context: Context): Map<String, String> {
            val granted = context.contentResolver.persistedUriPermissions
                .filter { it.isReadPermission && it.isWritePermission }
                .map { it.uri.toString() }
                .toSet()
            return trees(context).filter { (_, uri) ->
                (uri in granted).also { if (!it) Log.w(TAG, "tree skipped: revoked") }
            }
        }
    }
}
