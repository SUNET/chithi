package `in`.kushaldas.chithi

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.annotation.Keep
import androidx.browser.customtabs.CustomTabsIntent
import androidx.core.content.FileProvider
import java.io.File

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  /**
   * Invoked from Rust via JNI (see `commands::oauth::open_oauth_url`).
   * A Custom Tab keeps this activity in the task stack, so in-flight
   * HTTP polls against the OIDC token endpoint don't stall the way they
   * do when the browser is launched as a separate task.
   */
  @Suppress("unused")
  fun openCustomTab(url: String) {
    runOnUiThread {
      val intent = CustomTabsIntent.Builder()
        .setShowTitle(true)
        .build()
      intent.launchUrl(this, Uri.parse(url))
    }
  }

  @Keep
  fun openAttachment(path: String, mime: String): Boolean {
    return try {
      val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", File(path))
      val detectedType = contentResolver.getType(uri)
      val type = detectedType?.takeUnless { it == "application/octet-stream" } ?: mime
      val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, type)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      startActivity(intent)
      true
    } catch (_: ActivityNotFoundException) {
      false
    }
  }
}
