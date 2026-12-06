//! The gangli app's native side (Android; the app is in android/). The app loads this library
//! (`libgangli.so`) and runs the node in its own process, where the Java VM is at hand: Android's DNS settings
//! and its certificate store are only reachable through it (n0-dns-resolver reads the DNS servers,
//! rustls-platform-verifier checks HTTPS certificates, both over JNI). A process of its own would have no
//! Java VM, and those crates abort without one.
//!
//! Java side: `com.mefistofelix.gangli.Node`, with `init(context, dataDir)`, `startNode()`, `stopNode()` and
//! `nativeCall(op, arg)` (`status`, `join`, `leave`; JSON back, `{"error": …}` on failure).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject, JString};
use jni::{Env, EnvUnowned};
use serde_json::{json, Value};

/// The running node's stop flag (`None`: no node runs).
static NODE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static READY: OnceLock<()> = OnceLock::new();

fn init(env: &mut Env, context: JObject, data_dir: &str, device: &str) -> jni::errors::Result<()> {
    if READY.get().is_some() {
        return Ok(());
    }
    // The node's files (gangli.node, gangli.log) in the app's private folder (paths.rs); its shell; the
    // device's name (inventory.rs: Android's host name is "localhost").
    unsafe {
        std::env::set_var("GANGLI_DEVICE_NAME", device);
        std::env::set_var("GANGLI_DATA_DIR", data_dir);
        std::env::set_var("HOME", data_dir);
        std::env::set_var("SHELL", "/system/bin/sh");
    }
    let vm = env.get_java_vm()?;
    // The application context, kept for the life of the process.
    let global = env.new_global_ref(&context)?;
    unsafe { ndk_context::initialize_android_context(vm.get_raw().cast(), global.into_raw().cast()) };
    rustls_platform_verifier::android::init_with_env(env, context)?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let _ = READY.set(());
    Ok(())
}

fn start_node() {
    let mut running = NODE.lock().unwrap();
    if running.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    *running = Some(stop.clone());
    let started = std::thread::Builder::new().name("gangli-node".into()).spawn(move || {
        crate::log_line("node started by the gangli app");
        crate::agent_loop(stop.clone());
        let mut running = NODE.lock().unwrap();
        if running.as_ref().is_some_and(|s| Arc::ptr_eq(s, &stop)) {
            *running = None;
        }
    });
    if started.is_err() {
        *running = None;
    }
}

fn call(op: &str, arg: &str) -> anyhow::Result<Value> {
    Ok(match op {
        "status" => {
            let mut v = crate::node_cmd::status_value()?;
            v["running"] = json!(NODE.lock().unwrap().is_some());
            v
        }
        "join" => json!({ "memberships": crate::node_cmd::join_codes(&[arg.to_string()])? }),
        "leave" => {
            crate::node_cmd::leave_network(arg)?;
            json!({ "left": arg })
        }
        _ => anyhow::bail!("unknown call {op}"),
    })
}

/// `static native String init(Context context, String dataDir, String deviceName)`: null, or why it failed.
#[no_mangle]
pub extern "system" fn Java_com_mefistofelix_gangli_Node_init<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    context: JObject<'caller>,
    data_dir: JString<'caller>,
    device: JString<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let dir = data_dir.try_to_string(env)?;
            let device = device.try_to_string(env)?;
            match init(env, context, &dir, &device) {
                Ok(()) => Ok(JString::null()),
                Err(e) => env.new_string(format!("{e}")),
            }
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

/// `static native void startNode()`: the node runs (once) in a thread of its own.
#[no_mangle]
pub extern "system" fn Java_com_mefistofelix_gangli_Node_startNode<'caller>(_env: EnvUnowned<'caller>, _class: JClass<'caller>) {
    if READY.get().is_some() {
        start_node();
    }
}

/// `static native void stopNode()`: the node stops (its sessions close, its consoles are told).
#[no_mangle]
pub extern "system" fn Java_com_mefistofelix_gangli_Node_stopNode<'caller>(_env: EnvUnowned<'caller>, _class: JClass<'caller>) {
    if let Some(stop) = NODE.lock().unwrap().as_ref() {
        stop.store(true, Ordering::SeqCst);
    }
}

/// `static native String nativeCall(String op, String arg)`: `status`, `join <public code>`, `leave <network>`.
#[no_mangle]
pub extern "system" fn Java_com_mefistofelix_gangli_Node_nativeCall<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    op: JString<'caller>,
    arg: JString<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let op = op.try_to_string(env)?;
            let arg = arg.try_to_string(env)?;
            let v = if READY.get().is_none() {
                json!({ "error": "not initialized" })
            } else {
                call(&op, &arg).unwrap_or_else(|e| json!({ "error": format!("{e:#}") }))
            };
            env.new_string(v.to_string())
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}
