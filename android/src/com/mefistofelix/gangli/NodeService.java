package com.mefistofelix.gangli;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

/**
 * Keeps the node running while this device is in a network, in a foreground service: its notification is
 * what Android asks for to keep it running in the background, and says that the device is managed. The node
 * itself runs in this process (Node, src/android.rs); leaving every network stops the service.
 */
public class NodeService extends Service {
    private static final String CHANNEL = "node";

    /** The node runs while the device is in a network, unless the user stopped it in the app. */
    static void start(Context c) {
        if (Node.member(c) && !stopped(c)) c.startForegroundService(new Intent(c, NodeService.class));
    }

    /** Stopped by the user in the app: it stays stopped (at boot too) until started there again. */
    static boolean stopped(Context c) {
        return c.getSharedPreferences("gangli", MODE_PRIVATE).getBoolean("stopped", false);
    }

    static void setStopped(Context c, boolean stopped) {
        c.getSharedPreferences("gangli", MODE_PRIVATE).edit().putBoolean("stopped", stopped).apply();
        if (stopped) stop(c);
        else start(c);
    }

    static void stop(Context c) {
        c.stopService(new Intent(c, NodeService.class));
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        Notification n = notification();
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        else startForeground(1, n);
        if (!Node.member(this)) {
            stopSelf();
            return START_NOT_STICKY;
        }
        Node.setup(this);
        Node.startNode();
        return START_STICKY;
    }

    private Notification notification() {
        NotificationManager nm = getSystemService(NotificationManager.class);
        NotificationChannel ch = new NotificationChannel(CHANNEL, "gangli node", NotificationManager.IMPORTANCE_LOW);
        ch.setShowBadge(false);
        nm.createNotificationChannel(ch);
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, Main.class), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.notify)
                .setContentTitle("gangli")
                .setContentText("This device can be reached by its gangli network")
                .setContentIntent(open)
                .setOngoing(true)
                .build();
    }

    @Override
    public void onDestroy() {
        Node.stopNode();
        super.onDestroy();
    }
}
