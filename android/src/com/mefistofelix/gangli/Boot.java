package com.mefistofelix.gangli;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** At boot and after an update of the app: the node starts again if this device is in a network. */
public class Boot extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String a = i.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(a) || Intent.ACTION_MY_PACKAGE_REPLACED.equals(a)) NodeService.start(c);
    }
}
