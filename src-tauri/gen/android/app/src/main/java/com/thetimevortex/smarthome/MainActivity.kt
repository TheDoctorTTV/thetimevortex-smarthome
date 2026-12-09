package com.thetimevortex.smarthome

import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Every app theme is dark, so always use light status/navigation bar
    // icons. The default (SystemBarStyle.auto) follows the phone's light/dark
    // mode and gave dark icons on a dark app when the phone was in light mode.
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
    askForLocalNetwork()
  }

  // Android 17+ blocks connections to devices on the Wi-Fi (our plugs)
  // unless the user allows "local network" access. Declared in AndroidManifest.xml.
  private fun askForLocalNetwork() {
    val perm = "android.permission.ACCESS_LOCAL_NETWORK"
    if (Build.VERSION.SDK_INT >= 37 &&
        checkSelfPermission(perm) != PackageManager.PERMISSION_GRANTED) {
      requestPermissions(arrayOf(perm), 1)
    }
  }
}
