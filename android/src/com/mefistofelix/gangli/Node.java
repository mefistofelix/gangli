package com.mefistofelix.gangli;

import android.content.Context;
import android.net.Uri;

import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * gangli itself, as a library (lib/<abi>/libgangli.so; src/android.rs): the node runs in this app's process,
 * where Android's DNS settings and certificate store are at hand. Its files (gangli.node, gangli.log) are in
 * the app's private folder.
 */
final class Node {
    private Node() {}

    static {
        System.loadLibrary("gangli");
    }

    private static native String init(Context context, String dataDir, String deviceName);

    static native void startNode();

    static native void stopNode();

    private static native String nativeCall(String op, String arg);

    private static boolean ready;

    /** Once per process, before anything else: the app's context and folder for gangli. */
    static synchronized void setup(Context c) {
        if (ready) return;
        String err = init(c.getApplicationContext(), c.getFilesDir().getPath(), deviceName(c));
        if (err != null) throw new IllegalStateException("gangli: " + err);
        ready = true;
    }

    /** The device's name as its owner set it (Settings → About), else the maker and model. */
    static String deviceName(Context c) {
        String n = null;
        try {
            n = android.provider.Settings.Global.getString(c.getContentResolver(), "device_name");
        } catch (Exception ignored) {
            // not readable here
        }
        if (n == null || n.trim().isEmpty()) {
            String maker = android.os.Build.MANUFACTURER, model = android.os.Build.MODEL;
            n = model.toLowerCase().startsWith(maker.toLowerCase()) ? model : maker + " " + model;
        }
        return n.trim();
    }

    /** `status`, `join <public code>`, `leave <network>`: the answer, or its error as the exception. */
    static JSONObject call(Context c, String op, String arg) throws Exception {
        setup(c);
        JSONObject v = new JSONObject(nativeCall(op, arg == null ? "" : arg));
        if (v.has("error")) throw new Exception(v.getString("error"));
        return v;
    }

    static String read(InputStream in) throws java.io.IOException {
        try (InputStream i = in) {
            java.io.ByteArrayOutputStream b = new java.io.ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            for (int n; (n = i.read(buf)) > 0; ) b.write(buf, 0, n);
            return b.toString("UTF-8");
        }
    }

    /** This device is in at least one network (the node has something to do). */
    static boolean member(Context c) {
        try {
            return read(new FileInputStream(new File(c.getFilesDir(), "gangli.node"))).contains("[[network]]");
        } catch (Exception e) {
            return false;
        }
    }

    private static final Pattern CODE = Pattern.compile("[A-Za-z2-7]{70,90}");

    /**
     * A public code from a join link (`…#join=<code>&name=…`, `gangli://join?code=…`) or from any text that
     * holds one (a pasted message). Null when there is none. The node refuses a private code by itself.
     */
    static String[] codeFrom(String text) {
        if (text == null) return null;
        text = text.trim();
        Uri u = Uri.parse(text);
        String code = null, name = null;
        if ("gangli".equals(u.getScheme())) {
            code = u.getQueryParameter("code");
            name = u.getQueryParameter("name");
        } else if (u.getFragment() != null && u.getFragment().contains("join=")) {
            Uri f = Uri.parse("x://x?" + u.getEncodedFragment());
            code = f.getQueryParameter("join");
            name = f.getQueryParameter("name");
        }
        if (code == null) {
            Matcher m = CODE.matcher(text);
            if (m.find()) code = m.group();
        }
        if (code == null) return null;
        return new String[] {code.toLowerCase(), name == null ? "" : name};
    }
}
