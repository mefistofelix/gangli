package com.mefistofelix.gangli;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.verify.domain.DomainVerificationManager;
import android.content.pm.verify.domain.DomainVerificationUserState;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.Settings;
import android.text.InputType;
import android.text.format.DateUtils;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.text.DateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The app's one screen: whether the node runs (start / stop), each network with the consoles connected right
 * now, joining from a link or a pasted code, leaving, and the few things Android must be asked for (the
 * notification, running in the background, opening join links directly).
 */
public class Main extends Activity {
    private static final String LINK_HOST = "mefistofelix.github.io";
    private static final int ACCENT = 0xff23a99b, GOOD = 0xff3ccb7c, WEAK = 0xff95a09e, WARN = 0xffe39a3c, CARD = 0xff1e2423;

    private final ExecutorService bg = Executors.newSingleThreadExecutor();
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable tick = this::refresh;
    private LinearLayout page;
    private boolean visible;

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private TextView text(String s, int sp, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(sp);
        if (color != 0) t.setTextColor(color);
        if (bold) t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, dp(2), 0, dp(2));
        return t;
    }

    private Button button(String s, boolean primary, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setTextSize(16);
        b.setOnClickListener(l);
        GradientDrawable bgd = new GradientDrawable();
        bgd.setCornerRadius(dp(12));
        if (primary) {
            bgd.setColor(ACCENT);
            b.setTextColor(Color.WHITE);
        } else {
            bgd.setColor(0x00000000);
            bgd.setStroke(dp(1), 0xff3a4442);
            b.setTextColor(0xffe8eceb);
        }
        b.setBackground(bgd);
        b.setPadding(dp(16), dp(12), dp(16), dp(12));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(12);
        b.setLayoutParams(lp);
        return b;
    }

    private LinearLayout card() {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setPadding(dp(16), dp(14), dp(16), dp(16));
        GradientDrawable bgd = new GradientDrawable();
        bgd.setCornerRadius(dp(16));
        bgd.setColor(CARD);
        c.setBackground(bgd);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(14);
        c.setLayoutParams(lp);
        page.addView(c);
        return c;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(16), dp(16), dp(16), dp(24));
        ScrollView sv = new ScrollView(this);
        // below the status bar and above the navigation bar (Android 15+ draws apps edge to edge)
        sv.setFitsSystemWindows(true);
        sv.setBackgroundColor(0xff151918);
        sv.addView(page);
        setContentView(sv);
        page.addView(text("gangli", 28, Color.WHITE, true));
        page.addView(text("Loading…", 14, WEAK, false));
        handle(getIntent());
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        handle(i);
    }

    @Override
    protected void onResume() {
        super.onResume();
        visible = true;
        NodeService.start(this);
        refresh();
    }

    @Override
    protected void onPause() {
        super.onPause();
        visible = false;
        ui.removeCallbacks(tick);
    }

    /** Opened from a join link: ask, then join. */
    private void handle(Intent i) {
        if (i == null || !Intent.ACTION_VIEW.equals(i.getAction()) || i.getData() == null) return;
        String[] c = Node.codeFrom(i.getData().toString());
        i.setData(null);
        if (c == null) toast("This link has no gangli code");
        else confirmJoin(c[0], c[1]);
    }

    /** Reads the node's state (in this process, no network) every 2 s while the screen is shown. */
    private void refresh() {
        ui.removeCallbacks(tick);
        bg.execute(() -> {
            JSONObject st = null;
            String err = null;
            try {
                st = Node.call(this, "status", null);
            } catch (Exception e) {
                err = e.getMessage();
            }
            JSONObject s = st;
            String e = err;
            ui.post(() -> {
                show(s, e);
                ui.removeCallbacks(tick);
                if (visible) ui.postDelayed(tick, 2000);
            });
        });
    }

    private void show(JSONObject st, String err) {
        page.removeAllViews();
        page.addView(text("gangli", 28, Color.WHITE, true));
        page.addView(text(Node.deviceName(this), 14, WEAK, false));
        page.addView(new View(this), new LinearLayout.LayoutParams(1, dp(12)));
        if (st == null) {
            LinearLayout c = card();
            c.addView(text("gangli does not start here", 18, WARN, true));
            c.addView(text(String.valueOf(err), 14, WEAK, false));
            return;
        }
        JSONArray list = st.optJSONArray("networks");
        int n = list == null ? 0 : list.length();
        boolean running = st.optBoolean("running");
        boolean stopped = NodeService.stopped(this);

        // This device: does the node run?
        LinearLayout dev = card();
        dev.addView(text("This device", 13, WEAK, true));
        if (n == 0) {
            dev.addView(text("○  Not in any network", 20, WEAK, true));
            dev.addView(text("Tap the join link you received, or paste it below.", 14, WEAK, false));
        } else if (running) {
            dev.addView(text("●  Node running", 20, GOOD, true));
            dev.addView(text("The consoles of its networks can reach this device and its local network.", 14, WEAK, false));
            dev.addView(button("Stop the node", false, v -> confirmStop()));
        } else if (stopped) {
            dev.addView(text("○  Node stopped", 20, WARN, true));
            dev.addView(text("No console can reach this device until you start it again.", 14, WEAK, false));
            dev.addView(button("Start the node", true, v -> {
                NodeService.setStopped(this, false);
                refresh();
            }));
        } else {
            dev.addView(text("◌  Starting…", 20, WEAK, true));
        }

        // Each network: admitted? consoles connected now?
        for (int i = 0; i < n; i++) {
            JSONObject m = list.optJSONObject(i);
            String name = m.optString("name");
            LinearLayout c = card();
            c.addView(text("Network", 13, WEAK, true));
            c.addView(text(name, 20, Color.WHITE, true));
            boolean admitted = "admitted".equals(m.optString("state"));
            if (admitted) {
                c.addView(text("Admitted as " + m.optString("node_name"), 14, WEAK, false));
            } else {
                c.addView(text("Waiting to be admitted: it happens when gangli is open on the owner's computer", 14, WARN, false));
                String e = m.optString("error", "");
                if (!e.isEmpty() && !"null".equals(e)) c.addView(text(e, 13, WEAK, false));
            }
            JSONArray on = m.optJSONArray("connected");
            if (on != null && on.length() > 0) {
                List<String> who = new ArrayList<>();
                for (int k = 0; k < on.length(); k++) {
                    JSONObject x = on.optJSONObject(k);
                    long since = x.optLong("since");
                    who.add(x.optString("name") + (since > 0 ? " (since " + DateFormat.getTimeInstance(DateFormat.SHORT).format(new Date(since * 1000)) + ")" : ""));
                }
                c.addView(text("●  Connected now: " + String.join(", ", who), 15, GOOD, true));
            } else if (running) {
                long last = m.optLong("last_connected");
                String ago = last > 0 ? " (last one " + DateUtils.getRelativeTimeSpanString(last * 1000) + ")" : "";
                c.addView(text("○  No console connected now" + ago, 15, WEAK, false));
            }
            c.addView(button("Leave " + name, false, v -> leave(name)));
        }

        // Join
        LinearLayout j = card();
        j.addView(text(n == 0 ? "Join a network" : "Join another network", 17, Color.WHITE, true));
        j.addView(text("Tap the join link you received (WhatsApp, a mail), or copy it and paste it here.", 14, WEAK, false));
        j.addView(button("Paste a join link or code", n == 0, v -> paste()));

        // What Android must be asked for
        boolean needNotify = n > 0 && !notifications(), needBg = n > 0 && !background(), needLinks = !linksDirect();
        if (needNotify || needBg || needLinks) {
            LinearLayout s = card();
            s.addView(text("Setup", 17, Color.WHITE, true));
            if (needNotify) {
                s.addView(text("Let gangli show its notification (it says the node runs).", 14, WEAK, false));
                s.addView(button("Allow the notification", true, v -> requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1)));
            }
            if (needBg) {
                s.addView(text("Without this, Android may stop the node when the phone sleeps.", 14, WEAK, false));
                s.addView(button("Let gangli run in the background", true, v -> askBattery()));
            }
            if (needLinks) {
                s.addView(text("Optional: join links open gangli directly instead of the browser.", 14, WEAK, false));
                s.addView(button("Open join links in gangli", false, v -> openLinkSettings()));
            }
        }

        TextView f = text(st.optString("version") + " · node id " + st.optString("node_id"), 12, WEAK, false);
        f.setTextIsSelectable(true);
        page.addView(f);
    }

    private void confirmStop() {
        new AlertDialog.Builder(this)
                .setTitle("Stop the node?")
                .setMessage("No console can reach this device until you start it again here (also after a restart).")
                .setPositiveButton("Stop", (dlg, w) -> {
                    NodeService.setStopped(this, true);
                    refresh();
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void paste() {
        String clip = "";
        ClipboardManager cm = getSystemService(ClipboardManager.class);
        ClipData d = cm.getPrimaryClip();
        if (d != null && d.getItemCount() > 0 && d.getItemAt(0).getText() != null) clip = d.getItemAt(0).getText().toString();
        String[] c = Node.codeFrom(clip);
        if (c != null) {
            confirmJoin(c[0], c[1]);
            return;
        }
        EditText in = new EditText(this);
        in.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        in.setHint("join link or public code");
        new AlertDialog.Builder(this)
                .setTitle("Join a network")
                .setMessage("Paste the link (or the public code) you received.")
                .setView(in)
                .setPositiveButton("Next", (dlg, w) -> {
                    String[] x = Node.codeFrom(in.getText().toString());
                    if (x == null) toast("That is not a gangli link or code");
                    else confirmJoin(x[0], x[1]);
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void confirmJoin(String code, String name) {
        String net = name.isEmpty() ? "this network" : name;
        new AlertDialog.Builder(this)
                .setTitle("Join " + net + "?")
                .setMessage("This device becomes a machine of " + net + ": its owner can reach it and its local network, "
                        + "and run commands as the gangli app. You can stop the node or leave the network here at any time.")
                .setPositiveButton("Join", (dlg, w) -> bg.execute(() -> {
                    try {
                        Node.call(this, "join", code);
                        ui.post(() -> {
                            toast("Joined: a console of the network admits this device when it is open");
                            NodeService.setStopped(this, false);
                            if (Build.VERSION.SDK_INT >= 33 && !notifications()) {
                                requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1);
                            }
                            refresh();
                        });
                    } catch (Exception e) {
                        ui.post(() -> toast(e.getMessage()));
                    }
                }))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void leave(String name) {
        new AlertDialog.Builder(this)
                .setTitle("Leave " + name + "?")
                .setMessage("Its consoles can no longer reach this device; to come back, a new join link is needed.")
                .setPositiveButton("Leave", (dlg, w) -> bg.execute(() -> {
                    try {
                        Node.call(this, "leave", name);
                        ui.post(() -> {
                            if (!Node.member(this)) NodeService.stop(this);
                            refresh();
                        });
                    } catch (Exception e) {
                        ui.post(() -> toast(e.getMessage()));
                    }
                }))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private boolean notifications() {
        return Build.VERSION.SDK_INT < 33 || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
    }

    private boolean background() {
        PowerManager pm = getSystemService(PowerManager.class);
        return pm == null || pm.isIgnoringBatteryOptimizations(getPackageName());
    }

    private void askBattery() {
        try {
            startActivity(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + getPackageName())));
        } catch (ActivityNotFoundException e) {
            toast("This device has no such setting");
        }
    }

    /** Join links open the browser first unless the user lets this app open them (Android 12+). */
    private boolean linksDirect() {
        if (Build.VERSION.SDK_INT < 31) return true;
        try {
            DomainVerificationUserState s = getSystemService(DomainVerificationManager.class).getDomainVerificationUserState(getPackageName());
            Map<String, Integer> m = s == null ? null : s.getHostToStateMap();
            Integer v = m == null ? null : m.get(LINK_HOST);
            return v != null && v != DomainVerificationUserState.DOMAIN_STATE_NONE;
        } catch (Exception e) {
            return true;
        }
    }

    private void openLinkSettings() {
        try {
            startActivity(new Intent(Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS, Uri.parse("package:" + getPackageName())));
            toast("Add the supported link " + LINK_HOST);
        } catch (ActivityNotFoundException e) {
            toast("This device has no such setting");
        }
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_LONG).show();
    }
}
