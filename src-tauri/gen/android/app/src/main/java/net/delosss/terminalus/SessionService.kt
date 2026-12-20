package net.delosss.terminalus

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/** Runs while SSH sessions are open, so Android does not freeze the app and drop them. */
class SessionService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val count = intent?.getIntExtra(COUNT, 1) ?: 1
    getSystemService(NotificationManager::class.java).createNotificationChannel(
      NotificationChannel(CHANNEL, "Open sessions", NotificationManager.IMPORTANCE_LOW)
    )
    val type = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
    ServiceCompat.startForeground(this, 1, notification(count), type)
    return START_NOT_STICKY
  }

  // Swiped away from recents: the sessions are gone with the page.
  override fun onTaskRemoved(rootIntent: Intent?) = stopSelf()

  private fun notification(count: Int): Notification {
    val open = PendingIntent.getActivity(
      this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
    )
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_session)
      .setContentTitle("SSH sessions: $count")
      .setContentIntent(open)
      .setOngoing(true)
      .build()
  }

  companion object {
    private const val CHANNEL = "sessions"
    private const val COUNT = "count"

    fun update(context: Context, count: Int) {
      val intent = Intent(context, SessionService::class.java).putExtra(COUNT, count)
      if (count == 0) {
        context.stopService(intent)
        return
      }
      // Android refuses to start it from the background; the count then
      // simply stays as it was.
      runCatching { context.startForegroundService(intent) }
    }
  }
}
