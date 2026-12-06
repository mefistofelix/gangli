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
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.Settings;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The app's one screen: the networks this device is in (and whether a console admitted it), joining from a
 * link or a pasted code, leaving, and the few things Android must be asked for (the notification, running in
 * the background, opening join links directly).
 */
public class Main extends Activity {
    private static final String LINK_HOST = "mefistofelix.github.io";

    private final ExecutorService bg = Executors.newSingleThreadExecutor();
    private final Handler ui = new Handler(Looper.getMainLooper());
    private LinearLayout nets;
    private TextView state, footer;
    private Button notifyBtn, batteryBtn, linksBtn;
    private boolean visible;

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private TextView text(String s, int sp, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(sp);
        if (bold) t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, dp(4), 0, dp(4));
        return t;
    }

    private Button button(String s, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setOnClickListener(l);
        return b;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(20), dp(24), dp(20), dp(24));
        box.addView(text("gangli", 26, true));
        state = text("", 16, false);
        box.addView(state);
        nets = new LinearLayout(this);
        nets.setOrientation(LinearLayout.VERTICAL);
        nets.setPadding(0, dp(8), 0, dp(8));
        box.addView(nets);
        box.addView(button("Paste a join link or code", v -> paste()));
        notifyBtn = button("Show gangli's notification", v -> requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1));
        batteryBtn = button("Let gangli run in the background", v -> askBattery());
        linksBtn = button("Open join links directly in gangli", v -> openLinkSettings());
        box.addView(notifyBtn);
        box.addView(batteryBtn);
        box.addView(linksBtn);
        footer = text("", 12, false);
        footer.setPadding(0, dp(16), 0, 0);
        footer.setTextIsSelectable(true);
        box.addView(footer);
        ScrollView sv = new ScrollView(this);
        // below the status bar and above the navigation bar (Android 15+ draws apps edge to edge)
        sv.setFitsSystemWindows(true);
        sv.addView(box);
        setContentView(sv);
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
    }

    /** Opened from a join link: ask, then join. */
    private void handle(Intent i) {
        if (i == null || !Intent.ACTION_VIEW.equals(i.getAction()) || i.getData() == null) return;
        String[] c = Node.codeFrom(i.getData().toString());
        i.setData(null);
        if (c == null) toast("This link has no gangli code");
        else confirmJoin(c[0], c[1]);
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
                        + "and run commands as the gangli app. You can leave the network here at any time.")
                .setPositiveButton("Join", (dlg, w) -> bg.execute(() -> {
                    try {
                        Node.call(this, "join", code);
                        ui.post(() -> {
                            toast("Joined: a console of the network admits this device when it is open");
                            NodeService.start(this);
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
                .setMessage("Its consoles can no longer reach this device.")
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

    private final Runnable tick = this::refresh;

    /** Reads the node's state (a local command, every 3 s while the screen is shown). */
    private void refresh() {
        ui.removeCallbacks(tick);
        bg.execute(() -> {
            JSONObject st;
            try {
                st = Node.call(this, "status", null);
            } catch (Exception e) {
                st = null;
                String msg = e.getMessage();
                ui.post(() -> state.setText("gangli does not start here: " + msg));
            }
            JSONObject s = st;
            ui.post(() -> {
                if (s != null) show(s);
                ui.removeCallbacks(tick);
                if (visible) ui.postDelayed(tick, 3000);
            });
        });
    }

    private void show(JSONObject st) {
        JSONArray list = st.optJSONArray("networks");
        int n = list == null ? 0 : list.length();
        if (n == 0) state.setText("Not in any network yet. Tap the join link you received, or paste it here.");
        else if (st.optBoolean("running")) state.setText("Running: this device can be reached by the consoles of its network" + (n > 1 ? "s." : "."));
        else state.setText("Starting…");
        nets.removeAllViews();
        for (int i = 0; i < n; i++) {
            JSONObject m = list.optJSONObject(i);
            String name = m.optString("name");
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            LinearLayout col = new LinearLayout(this);
            col.setOrientation(LinearLayout.VERTICAL);
            col.addView(text(name, 18, true));
            boolean admitted = "admitted".equals(m.optString("state"));
            String detail = admitted
                    ? "admitted as " + m.optString("node_name")
                    : "waiting for a console of " + name + " to admit it (it does when gangli is open on the owner's computer)";
            String err = m.optString("error", "");
            if (!admitted && !err.isEmpty() && !"null".equals(err)) detail += "\n" + err;
            col.addView(text(detail, 14, false));
            row.addView(col, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
            row.addView(button("Leave", v -> leave(name)));
            nets.addView(row);
        }
        notifyBtn.setVisibility(n > 0 && !notifications() ? View.VISIBLE : View.GONE);
        batteryBtn.setVisibility(n > 0 && !background() ? View.VISIBLE : View.GONE);
        linksBtn.setVisibility(!linksDirect() ? View.VISIBLE : View.GONE);
        footer.setText(st.optString("version") + "\nnode id " + st.optString("node_id"));
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_LONG).show();
    }
}
