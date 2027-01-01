package org.wenxingtu.mobile

import android.os.Build
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File

class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "org.wenxingtu.mobile/storage")
            .setMethodCallHandler { call, result ->
                if (call.method != "root") {
                    result.notImplemented()
                } else {
                    val root = File(noBackupFilesDir, "WenXingTu")
                    if (root.isDirectory || root.mkdirs()) result.success(root.absolutePath)
                    else result.error("storage", "无法打开本机档案。", null)
                }
            }
    }
}
