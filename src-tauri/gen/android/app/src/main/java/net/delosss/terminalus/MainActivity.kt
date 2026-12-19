package net.delosss.terminalus

import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    val bars = SystemBarStyle.dark(Color.TRANSPARENT)
    enableEdgeToEdge(bars, bars)
    super.onCreate(savedInstanceState)
    // Shrink the page to what the system bars, the camera cutout and the
    // keyboard leave free, so the terminal always knows its real size.
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.rgb(0x0e, 0x11, 0x13))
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

  override fun onWebViewCreate(webView: WebView) {
    webView.addJavascriptInterface(Bridge(), "TerminalusAndroid")
    // Without this the first keys from a hardware keyboard miss the page.
    webView.isFocusableInTouchMode = true
    webView.post { webView.requestFocus() }
  }

  private inner class Bridge {
    @JavascriptInterface
    fun setSessions(count: Int) = runOnUiThread { SessionService.update(this@MainActivity, count) }
  }
}
