package com.familyfinance.local

import android.graphics.Color
import android.os.Bundle
import android.view.View
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Android 15/16 enforce edge-to-edge. Keep the WebView inside the real
    // system bars/cutout and reserve a contrasting surface for system icons.
    val bars = Color.rgb(27, 30, 34)
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(bars),
      navigationBarStyle = SystemBarStyle.dark(bars)
    )
    super.onCreate(savedInstanceState)
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(bars)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
      // The WebView already occupies only the safe area; don't apply the
      // same inset again in CSS. IME space is reserved above the keyboard.
      WindowInsetsCompat.CONSUMED
    }
    ViewCompat.requestApplyInsets(content)
  }
}
