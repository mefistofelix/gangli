package com.mefistofelix.gangli;

import android.content.Context;
import android.net.Uri;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** The gangli binary of this app (lib/<abi>/libgangli.so) and its files (the app's private folder). */
final class Node {
    private Node() {}

    static File exe(Context c) {
        return new File(c.getApplicationInfo().nativeLibraryDir, "libgangli.so");
    }

    /** `gangli <args>` with its files in the app's private folder (gangli.node, gangli.log). */
    static ProcessBuilder command(Context c, String... args) {
        List<String> cmd = new ArrayList<>();
        cmd.add(exe(c).getPath());
        cmd.addAll(Arrays.asList(args));
        ProcessBuilder pb = new ProcessBuilder(cmd);
        Map<String, String> env = pb.environment();
        String home = c.getFilesDir().getPath();
        env.put("GANGLI_DATA_DIR", home);
        env.put("HOME", home);
        env.put("TMPDIR", c.getCacheDir().getPath());
        env.put("SHELL", "/system/bin/sh");
        pb.directory(c.getFilesDir());
        return pb;
    }

    /** A short command (`--json status`, `join`, `leave`): its output, or its error as the exception. */
    static String run(Context c, String... args) throws Exception {
        ProcessBuilder pb = command(c, args);
        File err = new File(c.getCacheDir(), "command.err");
        pb.redirectError(err);
        Process p = pb.start();
        p.getOutputStream().close();
        String out = read(p.getInputStream());
        int code = p.waitFor();
        if (code != 0) {
            String e = read(new FileInputStream(err)).trim();
            throw new Exception(e.isEmpty() ? "gangli failed (" + code + ")" : e.replaceFirst("^gangli: ", ""));
        }
        return out;
    }

    static String read(InputStream in) throws java.io.IOException {
        try (InputStream i = in) {
            ByteArrayOutputStream b = new ByteArrayOutputStream();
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
