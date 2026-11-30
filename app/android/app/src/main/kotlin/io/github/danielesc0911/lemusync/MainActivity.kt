package io.github.danielesc0911.lemusync

import android.os.Bundle
import io.flutter.embedding.android.FlutterFragmentActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

// FlutterFragmentActivity is a ComponentActivity, which the Activity Result API needs.
class MainActivity : FlutterFragmentActivity() {
    private lateinit var picker: TreePicker

    override fun onCreate(savedInstanceState: Bundle?) {
        Bridge.initTls(applicationContext)
        picker = TreePicker(this, savedInstanceState) // registers the result launcher before the activity starts
        super.onCreate(savedInstanceState)
        HostStarter.start(applicationContext)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        picker.save(outState)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        picker.register(flutterEngine.dartExecutor.binaryMessenger)
        // SP1 probe only (app/tool/sp1_probe.dart): calls UniFFI from Kotlin.
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "lemusync/sp1")
            .setMethodCallHandler { call, result ->
                if (call.method == "enginePing") {
                    result.success(uniffi.lemusync.enginePing())
                } else {
                    result.notImplemented()
                }
            }
    }
}
