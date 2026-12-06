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
import android.os.SystemClock;
import android.util.Log;

import java.io.File;

/**
 * Runs the node (`gangli node`) while this device is in a network, in a foreground service: its notification
 * is what Android asks for to keep it running in the background, and says that the device is managed. The node
 * is restarted if it stops; leaving every network stops the service.
 */
public class NodeService extends Service {
    private static final String TAG = "gangli";
    private static final String CHANNEL = "node";
    static volatile boolean running;

    private volatile boolean stopping;
    private volatile Process proc;
    private Thread thread;

    static void start(Context c) {
        if (Node.member(c)) c.startForegroundService(new Intent(c, NodeService.class));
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
        if (thread == null) {
            thread = new Thread(this::loop, "gangli-node");
            thread.start();
        }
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

    /** A node left by an earlier run of this app (its process was killed, not the node): stop it, so that one
     *  node runs with this device's key. Only this app's own processes are visible in /proc. */
    private void stopLeftover() {
        String exe = Node.exe(this).getPath();
        File[] procs = new File("/proc").listFiles();
        if (procs == null) return;
        int me = android.os.Process.myPid();
        for (File d : procs) {
            int pid;
            try {
                pid = Integer.parseInt(d.getName());
            } catch (NumberFormatException e) {
                continue;
            }
            if (pid == me) continue;
            try {
                String cmdline = Node.read(new java.io.FileInputStream(new File(d, "cmdline")));
                if (!cmdline.startsWith(exe + "\0node")) continue;
                Log.i(TAG, "stopping a leftover node (" + pid + ")");
                android.os.Process.sendSignal(pid, 15);
                for (int i = 0; i < 50 && d.exists(); i++) SystemClock.sleep(100);
                if (d.exists()) android.os.Process.killProcess(pid);
            } catch (Exception ignored) {
                // gone, or not ours
            }
        }
    }

    private void loop() {
        stopLeftover();
        long delay = 2000;
        while (!stopping) {
            if (!Node.member(this)) {
                stopSelf();
                break;
            }
            long started = SystemClock.elapsedRealtime();
            try {
                ProcessBuilder pb = Node.command(this, "node");
                pb.redirectOutput(new File("/dev/null"));
                pb.redirectErrorStream(true);
                Process p = pb.start();
                proc = p;
                running = true;
                int code = p.waitFor();
                Log.i(TAG, "node ended (" + code + ")");
            } catch (Exception e) {
                Log.w(TAG, "node: " + e);
            } finally {
                running = false;
                proc = null;
            }
            if (stopping) break;
            // Back off while it keeps failing; a node that ran a while is restarted at once.
            delay = SystemClock.elapsedRealtime() - started > 60_000 ? 2000 : Math.min(delay * 2, 60_000);
            SystemClock.sleep(delay);
        }
    }

    @Override
    public void onDestroy() {
        stopping = true;
        Process p = proc;
        if (p != null) p.destroy();
        super.onDestroy();
    }
}
