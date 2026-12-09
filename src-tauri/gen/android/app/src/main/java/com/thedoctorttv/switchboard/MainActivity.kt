package com.thedoctorttv.switchboard

import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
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
