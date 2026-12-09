package com.thetimevortex.smarthome

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class InstallArgs {
  var path: String? = null
}

// In-app updates: Rust (src/updates.rs) downloads the apk into the cache
// folder, then calls `install`, which hands it to Android's package installer.
// Android always asks the user to confirm; apps can't install silently.
@TauriPlugin
class ApkInstallerPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun install(invoke: Invoke) {
    val path = invoke.parseArgs(InstallArgs::class.java).path
    val file = path?.let { File(it) }
    if (file == null || !file.isFile) {
      invoke.reject("The downloaded update is missing")
      return
    }

    // Android 8+: the user has to allow "Install unknown apps" for this app
    // once. If it isn't allowed yet, open that setting instead.
    if (Build.VERSION.SDK_INT >= 26 && !activity.packageManager.canRequestPackageInstalls()) {
      val settings = Intent(
        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
        Uri.parse("package:${activity.packageName}")
      )
      activity.startActivity(settings)
      invoke.reject("Allow \"Install unknown apps\" for this app, then press Install again")
      return
    }

    // Matches the FileProvider in AndroidManifest.xml (cache-path in file_paths.xml).
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
    val intent = Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uri, "application/vnd.android.package-archive")
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    activity.startActivity(intent)
    invoke.resolve()
  }
}
