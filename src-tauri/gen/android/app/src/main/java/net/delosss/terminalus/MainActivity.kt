package net.delosss.terminalus

import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

class MainActivity : TauriActivity() {
  private var page: WebView? = null
  private val askLocalNetwork = registerForActivityResult(ActivityResultContracts.RequestPermission()) {
    page?.evaluateJavascript("window.dispatchEvent(new Event('localnetwork'))", null)
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    val bars = SystemBarStyle.dark(Color.TRANSPARENT)
    enableEdgeToEdge(bars, bars)
    super.onCreate(savedInstanceState)
    // Shrink the page to what the system bars, the camera cutout and the
    // keyboard leave free, so the terminal always knows its real size.
    val content = findViewById<View>(android.R.id.content)
    setBars(if (isSystemDark()) Color.rgb(0x11, 0x12, 0x1f) else Color.rgb(0xef, 0xec, 0xf8), isSystemDark())
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val free = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      view.setPadding(free.left, free.top, free.right, free.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  private fun isSystemDark() =
    resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

  /** Colours what lies behind the system bars and picks readable icons for them. */
  private fun setBars(color: Int, dark: Boolean) {
    findViewById<View>(android.R.id.content).setBackgroundColor(color)
    WindowInsetsControllerCompat(window, window.decorView).run {
      isAppearanceLightStatusBars = !dark
      isAppearanceLightNavigationBars = !dark
    }
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    page?.evaluateJavascript("window.dispatchEvent(new Event('systemtheme'))", null)
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(Bridge(), "TerminalusAndroid")
    // Without this the first keys from a hardware keyboard miss the page.
    webView.isFocusableInTouchMode = true
    webView.post { webView.requestFocus() }
  }

  private inner class Bridge {
    @JavascriptInterface
    fun isSystemDark() = this@MainActivity.isSystemDark()

    @JavascriptInterface
    fun setBars(color: String, dark: Boolean) =
      runOnUiThread { this@MainActivity.setBars(Color.parseColor(color), dark) }

    /** Since Android 17 servers on the local network need the user's permission. */
    @JavascriptInterface
    fun hasLocalNetwork() =
      Build.VERSION.SDK_INT < 37 || checkSelfPermission(LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED

    /** Sends "localnetwork" to the page once the user has answered. */
    @JavascriptInterface
    fun requestLocalNetwork() = runOnUiThread { askLocalNetwork.launch(LOCAL_NETWORK) }

    @JavascriptInterface
    fun setSessions(count: Int) = runOnUiThread { SessionService.update(this@MainActivity, count) }
  }

  private companion object {
    const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
  }
}
