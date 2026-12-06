//! Console CLI commands: they run on the open console (GUI / tray / `console run`) when there is one, or in
//! a one-shot console in this process ([`crate::ipc::call`]), with human or `--json` output.

use anyhow::Result;
use serde_json::{json, Value};

use crate::inventory::Inventory;
use crate::ipc::{self, IpcOp, NodeView};
use crate::proto::PathInfo;
use crate::util::{human_ago, human_bytes, now};

fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn print_codes(v: &Value) {
    let n = v["network"].as_str().unwrap_or("");
    println!("network {n}");
    println!();
    println!("public code — for the machines to manage (`gangli node --code …`, `gangli install --code …`):");
    println!("  {}", v["public_code"].as_str().unwrap_or(""));
    println!();
    println!("private code — full control of the network, for your consoles only (`gangli network add …`):");
    println!("  {}", v["private_code"].as_str().unwrap_or(""));
    println!("  keep it secret: whoever has it owns every machine of the network");
}

pub fn network_create(name: &str, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::NetworkCreate { name: name.to_string() })?;
    if json {
        print_json(&v);
    } else {
        print_codes(&v);
    }
    Ok(())
}

pub fn network_add(code: &str, name: Option<String>, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::NetworkAdd { code: code.to_string(), name })?;
    if json {
        print_json(&v);
    } else {
        println!("network {} added ({} machines found); see them with `gangli nodes`", v["network"].as_str().unwrap_or(""), v["machines"]);
    }
    Ok(())
}

pub fn network_codes(name: &str, qr: bool, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::NetworkCodes { name: name.to_string() })?;
    let (public, net) = (v["public_code"].as_str().unwrap_or(""), v["network"].as_str().unwrap_or(name));
    let url = crate::pair::network_url(public, net);
    let join = crate::pair::join_url(public, net);
    if json {
        let mut v = v;
        v["wallet_url"] = json!(url);
        v["join_url"] = json!(join);
        print_json(&v);
    } else {
        print_codes(&v);
        println!();
        println!("Android link — send it to a phone or TV with the gangli app; tapped there, it joins this network:");
        println!("  {join}");
    }
    if qr {
        // The public code only: a private code never goes into a QR (or a phone).
        eprint!(
            "\n{}Scan it with your phone's camera to keep this network in the gangli wallet (public code only).\n",
            crate::qr::terminal(&url)
        );
    }
    Ok(())
}

pub fn network_remove(name: &str, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::NetworkRemove { name: name.to_string() })?;
    if json {
        print_json(&v);
    } else {
        println!("network {name} removed from this console (the machines and the other consoles keep it)");
    }
    Ok(())
}

pub fn network_relays(name: &str, urls: Vec<String>, clear: bool, json: bool) -> Result<()> {
    let set = if clear { Some(vec![]) } else if urls.is_empty() { None } else { Some(urls) };
    let changed = set.is_some();
    let v = ipc::call(IpcOp::NetworkRelays { name: name.to_string(), set })?;
    if json {
        print_json(&v);
        return Ok(());
    }
    let list: Vec<&str> = v["relays"].as_array().map(|a| a.iter().filter_map(|u| u.as_str()).collect()).unwrap_or_default();
    if list.is_empty() {
        println!("{name}: the public n0 relays only");
    } else {
        println!("{name}: the public n0 relays, and");
        for u in &list {
            println!("  {u}");
        }
    }
    if changed {
        println!("sent to its online machines (the others get it when they come back)");
    }
    if let Some(r) = v["console_relay"].as_str().filter(|r| !r.is_empty()) {
        println!("this console is reachable at {r}");
    }
    Ok(())
}

pub fn nodes(network: Option<String>, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Nodes { network })?;
    if json {
        print_json(&v);
        return Ok(());
    }
    let rows: Vec<NodeView> = serde_json::from_value(v)?;
    print_nodes(&rows);
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).collect::<String>() + "…"
    }
}

fn link(p: &Option<PathInfo>, online: bool) -> String {
    match p {
        Some(p) => format!("{} {}ms", if p.relay { "relay" } else { "direct" }, p.rtt_ms),
        None if online => "connected".into(),
        None => String::new(),
    }
}

pub fn print_nodes(rows: &[NodeView]) {
    if rows.is_empty() {
        println!("no machines yet: run `gangli node --code <public code>` on them (`gangli network codes <name>`)");
        return;
    }
    println!(
        "{:<16} {:<10} {:<8} {:<12} {:<22} {:<7} {:<16} {:<16} {:>6} {:>15} {:<8} {:<13} {}",
        "NAME", "NETWORK", "STATE", "USER", "OS", "GANGLI", "LAN IP", "WAN IP", "RAM", "DISK FREE", "ACCESS", "LINK", "SINCE"
    );
    let t = now();
    for n in rows {
        let inv = n.inventory.clone().unwrap_or_default();
        let disk = inv
            .disks
            .iter()
            .max_by_key(|d| d.total)
            .map(|d| format!("{}/{}", human_bytes(d.avail), human_bytes(d.total)))
            .unwrap_or_default();
        let access = if inv.full_access { "full".to_string() } else { inv.service_user.clone() };
        let since = if n.online { n.since.unwrap_or(t) } else { n.last_seen };
        let ago = if since == 0 { "never".to_string() } else { human_ago(t.saturating_sub(since)) };
        println!(
            "{:<16} {:<10} {:<8} {:<12} {:<22} {:<7} {:<16} {:<16} {:>6} {:>15} {:<8} {:<13} {}",
            truncate(&n.name, 16),
            truncate(&n.network, 10),
            if n.online { "online" } else { "offline" },
            truncate(&inv.user_label(), 12),
            truncate(&inv.os_label(), 22),
            truncate(&inv.version, 7),
            inv.ips.first().cloned().unwrap_or_default(),
            inv.wan(),
            if inv.mem_total > 0 { human_bytes(inv.mem_total) } else { String::new() },
            disk,
            truncate(&access, 8),
            link(&n.path, n.online),
            ago
        );
    }
}

pub fn info(node: &str, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Info { node: node.to_string() })?;
    if json {
        print_json(&v);
        return Ok(());
    }
    let inv: Inventory = serde_json::from_value(v["inventory"].clone())?;
    let path: Option<PathInfo> = serde_json::from_value(v["path"].clone()).unwrap_or(None);
    let id = v["id"].as_str().unwrap_or("");
    println!("{} ({}) in {}", v["node"].as_str().unwrap_or(node), &id[..12.min(id.len())], v["network"].as_str().unwrap_or(""));
    println!("  os        {} ({}), kernel {}", inv.os_label(), inv.arch, inv.kernel);
    println!("  host      {}", inv.hostname);
    println!("  cpu       {} x {}", inv.cpus, inv.cpu);
    println!("  memory    {} free of {}", human_bytes(inv.mem_avail), human_bytes(inv.mem_total));
    for d in &inv.disks {
        println!("  disk      {} {} free of {}", d.mount, human_bytes(d.avail), human_bytes(d.total));
    }
    println!("  lan       {}", inv.ips.join(", "));
    if let Some(p) = v["place"].as_str().filter(|p| !p.is_empty()) {
        println!("  place     {p}");
    }
    if !inv.logged_in.is_empty() {
        println!("  logged in {}", inv.logged_in.join(", "));
    }
    let power = inv.power_label();
    if !power.is_empty() {
        println!("  power     {power}");
    }
    println!(
        "  access    {}",
        if inv.full_access { format!("full (runs as {})", inv.service_user) } else { format!("only {}", inv.service_user) }
    );
    println!("  users     {}", inv.users.join(", "));
    println!("  uptime    {}", human_ago(inv.uptime));
    println!("  gangli    {}", inv.version);
    if let Some(p) = path {
        println!("  link      {} {} ms, {}", if p.relay { "relay" } else { "direct" }, p.rtt_ms, p.remote);
    }
    Ok(())
}

pub fn forget(node: &str, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Forget { node: node.to_string() })?;
    if json {
        print_json(&v);
    } else {
        println!("{node} removed: it is refused from now on (it can come back only with the public code)");
    }
    Ok(())
}

pub fn status(json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Status)?;
    if json {
        print_json(&v);
        return Ok(());
    }
    println!("{}", crate::version_line());
    println!(
        "console id {} ({})",
        v["console_id"].as_str().unwrap_or(""),
        if v["open"].as_bool() == Some(true) { "open" } else { "not open: one-shot" }
    );
    let nets = v["networks"].as_array().cloned().unwrap_or_default();
    if nets.is_empty() {
        println!("no networks: `gangli network create <name>`, or `gangli network add <private code>`");
    }
    for n in nets {
        println!("{:<16} {} machines, {} consoles", n["name"].as_str().unwrap_or(""), n["nodes"], n["consoles"]);
    }
    Ok(())
}

pub fn stop(json: bool) -> Result<()> {
    let r = ipc::call_open(IpcOp::Stop)?;
    if json {
        print_json(&json!({ "stopped": r.is_some() }));
    } else if r.is_some() {
        println!("console closed");
    } else {
        println!("no console open");
    }
    Ok(())
}

fn print_api(v: &Value) {
    let on = v["enabled"].as_bool() == Some(true);
    println!("API {} — {}", if on { "enabled" } else { "disabled" }, v["url"].as_str().unwrap_or(""));
    if on {
        println!("  (served while a console is open: GUI / tray or `gangli console run`)");
    }
    let tokens = v["tokens"].as_array().cloned().unwrap_or_default();
    if tokens.is_empty() {
        println!("  no tokens: `gangli api token add <name> --scope read|admin`");
    }
    for t in tokens {
        println!("  token {:<16} scope {}", t["name"].as_str().unwrap_or(""), t["scope"].as_str().unwrap_or(""));
    }
}

pub fn api(op: IpcOp, json: bool, save: Option<std::path::PathBuf>) -> Result<()> {
    let adding = matches!(op, IpcOp::ApiTokenAdd { .. } | IpcOp::ApiTokenShow { .. });
    let v = ipc::call(op)?;
    if let (true, Some(path)) = (adding, &save) {
        // The token with what an AI agent needs to use it, readable by this user only.
        std::fs::write(path, v["instructions"].as_str().unwrap_or(""))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        if json {
            print_json(&json!({ "name": v["name"], "scope": v["scope"], "saved": path, "enabled": v["enabled"] }));
        } else {
            println!("token {} (scope {}) with instructions for an AI agent written to {}", v["name"].as_str().unwrap_or(""), v["scope"].as_str().unwrap_or(""), path.display());
            if v["enabled"].as_bool() != Some(true) {
                eprintln!("the API is disabled: `gangli api enable`");
            }
        }
        return Ok(());
    }
    if json {
        print_json(&v);
    } else if adding {
        println!("{}", v["token"].as_str().unwrap_or(""));
        eprintln!(
            "token {} (scope {}): use it as `Authorization: Bearer <token>` on {}{}",
            v["name"].as_str().unwrap_or(""),
            v["scope"].as_str().unwrap_or(""),
            v["url"].as_str().unwrap_or(""),
            if v["enabled"].as_bool() == Some(true) { "" } else { " — the API is disabled: `gangli api enable`" }
        );
    } else if v.get("removed").is_some() {
        println!("token {} removed", v["removed"].as_str().unwrap_or(""));
    } else {
        print_api(&v);
    }
    Ok(())
}

pub fn tunnel(op: IpcOp, json: bool) -> Result<()> {
    let v = ipc::call(op)?;
    if json {
        print_json(&v);
        return Ok(());
    }
    if let Some(name) = v.get("tunnel").and_then(|n| n.as_str()) {
        println!("tunnel {name} saved: {}", v["listen"].as_str().unwrap_or(""));
        if v["open"].as_bool() != Some(true) {
            println!("active while a console is open (GUI / tray or `gangli console run`)");
        }
        return Ok(());
    }
    if let Some(name) = v.get("removed").and_then(|n| n.as_str()) {
        println!("tunnel {name} removed");
        return Ok(());
    }
    let list = v.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        println!("no tunnels: `gangli tunnel add <name> --node <machine> --target <host:port>`");
    }
    for t in list {
        let state = match (t["enabled"].as_bool(), t["active"].as_bool()) {
            (Some(false), _) => "off",
            (_, Some(true)) => "active",
            _ => "on (console closed)",
        };
        println!(
            "{:<14} {:<22} → {:<22} via {:<14} {state}",
            t["name"].as_str().unwrap_or(""),
            t["listen"].as_str().unwrap_or(""),
            t["target"].as_str().unwrap_or(""),
            t["node"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

pub fn ssh(op: IpcOp, json: bool) -> Result<()> {
    let v = ipc::call(op)?;
    if json {
        print_json(&v);
        return Ok(());
    }
    if let Some(login) = v.get("login").and_then(|l| l.as_str()) {
        println!("login     {login}");
        println!("password  {}", v["password"].as_str().unwrap_or(""));
        println!("address   127.0.0.1:{}", v["port"]);
        println!("example   ssh -p {} {login}@127.0.0.1", v["port"]);
        return Ok(());
    }
    if let Some(i) = v.get("removed") {
        println!("login rule {i} removed");
        return Ok(());
    }
    if v.get("logins").is_none() {
        println!("login rule {} added: machines {}, users {}, password {}", v["index"], v["hosts"], v["users"], v["password"].as_str().unwrap_or(""));
        return Ok(());
    }
    println!(
        "SSH gateway {} on {}{}",
        if v["enabled"].as_bool() == Some(true) { "enabled" } else { "disabled" },
        v["listen"].as_str().unwrap_or(""),
        if v["open"].as_bool() == Some(true) { "" } else { " (runs while a console is open)" }
    );
    println!("log in as user+machine, e.g. ssh -p 2222 root+nas@127.0.0.1");
    println!();
    println!("login rules (the most specific match wins):");
    for r in v["logins"].as_array().cloned().unwrap_or_default() {
        println!(
            "  {:>2}. machines {:<20} users {:<16} password {}{}",
            r["index"],
            r["hosts"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default(),
            r["users"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default(),
            r["password"].as_str().unwrap_or(""),
            match r["keys"].as_u64() {
                Some(0) | None => String::new(),
                Some(n) => format!(", {n} key(s)"),
            }
        );
    }
    println!();
    println!("launchers (`gangli open <machine> --with <name>`):");
    for l in v["launchers"].as_array().cloned().unwrap_or_default() {
        println!("  {:<10} {}", l["name"].as_str().unwrap_or(""), l["command"].as_str().unwrap_or(""));
    }
    Ok(())
}

/// Fill the launcher and start the program (detached from this terminal).
pub fn open(node: &str, launcher: Option<String>, user: Option<String>, term: Option<String>, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Launch { node: node.to_string(), launcher, user, term })?;
    let argv: Vec<String> = serde_json::from_value(v["argv"].clone())?;
    let Some((prog, args)) = argv.split_first() else { anyhow::bail!("empty launcher command") };
    std::process::Command::new(prog)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("cannot start {prog}: {e} (fix its path in the [[launcher]] of gangli.console)"))?;
    if json {
        print_json(&json!({ "started": v["launcher"], "gateway_open": v["gateway_open"] }));
    } else {
        println!("{} started for {node}", v["launcher"].as_str().unwrap_or(""));
        if v["gateway_open"].as_bool() != Some(true) {
            eprintln!("note: the SSH gateway runs while a console is open (GUI / tray or `gangli console run`)");
        }
    }
    Ok(())
}

/// Run a command and wait; prints its stdout / stderr and exits with its code (`--json`: one object).
pub fn exec(node: &str, user: Option<String>, timeout: Option<u64>, command: String, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Exec { node: node.to_string(), user, command, timeout })?;
    let code = v["exit"].as_i64();
    if json {
        print_json(&v);
    } else {
        use std::io::Write;
        let _ = std::io::stdout().write_all(v["stdout"].as_str().unwrap_or("").as_bytes());
        let _ = std::io::stderr().write_all(v["stderr"].as_str().unwrap_or("").as_bytes());
        if v["timed_out"].as_bool() == Some(true) {
            eprintln!("gangli: timed out (the command may still be running: use `gangli job start` for long ones)");
        }
    }
    match code {
        Some(0) => Ok(()),
        Some(c) => std::process::exit(c as i32),
        None => std::process::exit(124),
    }
}

pub fn job(op: IpcOp, json: bool) -> Result<()> {
    let v = ipc::call(op)?;
    if json {
        print_json(&v);
        return Ok(());
    }
    if let Some(j) = v.get("job").and_then(|j| j.as_str()) {
        println!("{j}");
        eprintln!("output: gangli job output {} {j} --follow", v["node"].as_str().unwrap_or(""));
        return Ok(());
    }
    if let Some(j) = v.get("killed").and_then(|j| j.as_str()) {
        println!("job {j} stopped");
        return Ok(());
    }
    let t = now();
    let jobs = v["jobs"].as_array().cloned().unwrap_or_default();
    if jobs.is_empty() {
        println!("no jobs");
    }
    for j in jobs {
        let state = if j["running"].as_bool() == Some(true) { "running".to_string() } else { format!("exit {}", j["exit"]) };
        println!(
            "{:<10} {:<10} {:>8} started {} ago  as {:<10} {}",
            j["id"].as_str().unwrap_or(""),
            state,
            human_bytes(j["output"].as_u64().unwrap_or(0)),
            human_ago(t.saturating_sub(j["started"].as_u64().unwrap_or(t))),
            j["user"].as_str().unwrap_or(""),
            j["command"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

pub fn job_output(node: &str, job: &str, follow: bool, json: bool) -> Result<()> {
    let mut from = 0u64;
    loop {
        let v = ipc::call(IpcOp::JobOutput { node: node.to_string(), job: job.to_string(), from: Some(from) })?;
        if json && !follow {
            print_json(&v);
            return Ok(());
        }
        use std::io::Write;
        let _ = std::io::stdout().write_all(v["data"].as_str().unwrap_or("").as_bytes());
        let _ = std::io::stdout().flush();
        from = v["next"].as_u64().unwrap_or(from);
        if !follow || v["running"].as_bool() != Some(true) {
            if let Some(code) = v["exit"].as_i64() {
                if follow {
                    eprintln!("[job ended: exit {code}]");
                }
            }
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

pub fn update(nodes: Vec<String>, from: String, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Update { nodes, from })?;
    let list = v.as_array().cloned().unwrap_or_default();
    // Exit code 3 when some machine was not updated (scripts and agents can tell).
    let failed = list.iter().any(|r| r["ok"].as_bool() != Some(true));
    if json {
        print_json(&v);
    } else {
        if list.is_empty() {
            println!("no machine online to update");
        }
        for r in &list {
            if r["ok"].as_bool() == Some(true) {
                println!("{:<16} updating: {}", r["node"].as_str().unwrap_or(""), r["asset"].as_str().unwrap_or(""));
            } else {
                println!("{:<16} not updated: {}", r["node"].as_str().unwrap_or(""), r["error"].as_str().unwrap_or(""));
            }
        }
    }
    if failed {
        std::process::exit(3);
    }
    Ok(())
}

/// `gangli power NODE [--keep-awake off|plugged|always]`.
pub fn power(node: String, keep_awake: Option<crate::power::KeepAwake>, json: bool) -> Result<()> {
    let v = ipc::call(IpcOp::Power { node, keep_awake })?;
    if json {
        print_json(&v);
        return Ok(());
    }
    let p: crate::power::Power = serde_json::from_value(v["power"].clone())?;
    let inv = crate::inventory::Inventory { on_ac: p.on_ac, battery: p.battery, ..Default::default() };
    let label = crate::power::minutes_label;
    println!("{}", s_or(&inv.power_label(), "power source unknown"));
    if [p.sleep_ac, p.sleep_dc, p.hibernate_ac, p.hibernate_dc, p.display_ac, p.display_dc].iter().any(Option::is_some) {
        println!("its settings  {:>12} {:>12}", "plugged in", "on battery");
        for (what, ac, dc) in [("sleep", p.sleep_ac, p.sleep_dc), ("hibernate", p.hibernate_ac, p.hibernate_dc), ("screen off", p.display_ac, p.display_dc)] {
            if ac.is_some() || dc.is_some() {
                println!("  {what:<11} {:>12} {:>12}", label(ac), label(dc));
            }
        }
    }
    println!(
        "keep awake: {}{}",
        p.keep_awake.label(),
        match (p.keep_awake, p.awake) {
            (crate::power::KeepAwake::Off, _) => "",
            (_, true) => " (held now: it does not sleep while idle; the screen still turns off)",
            (_, false) => " (not held now: on battery)",
        }
    );
    Ok(())
}

fn s_or(s: &str, or: &str) -> String {
    if s.is_empty() {
        or.to_string()
    } else {
        s.to_string()
    }
}

/// `gangli restart`: only an open console (a one-shot one has nothing to restart).
pub fn restart(json: bool) -> Result<()> {
    let v = ipc::call_open(IpcOp::Restart)?.ok_or_else(|| anyhow::anyhow!("no open console in this folder"))?;
    if json {
        print_json(&v);
    } else {
        println!("the console restarts");
    }
    Ok(())
}

/// `gangli net [--probe]`.
pub fn net(probe: bool, json: bool) -> Result<()> {
    let v = ipc::call(if probe { IpcOp::NetProbe } else { IpcOp::Status })?;
    let n = &v["net"];
    if json {
        print_json(n);
        return Ok(());
    }
    println!("{}", n["summary"].as_str().unwrap_or(""));
    if let Some(a) = n["public_v4"].as_str().filter(|a| !a.is_empty()) {
        println!("public IPv4: {a}");
    }
    if let Some(a) = n["public_v6"].as_str().filter(|a| !a.is_empty()) {
        println!("public IPv6: {a}");
    }
    println!("{}", udp_port_text(n));
    Ok(())
}

/// One line about the console's UDP port, for the CLI and the GUI.
pub fn udp_port_text(n: &serde_json::Value) -> String {
    let port = n["port"].as_u64().unwrap_or(0);
    let fixed = n["fixed"].as_u64();
    let found = n["found"].as_bool() == Some(true);
    let probed = n["probed"].as_str().unwrap_or("");
    match fixed {
        Some(p) if p != port => format!("UDP port {port} now; {p} from the next start ({})", if found { "the router forwards it" } else { "set by hand" }),
        Some(p) if found => format!("UDP port {p}: the router forwards it here"),
        Some(p) => format!("UDP port {p} (set by hand)"),
        None if !probed.is_empty() => format!("UDP port {port} (random): no port forwarded to this computer was found"),
        None => format!("UDP port {port} (random); not yet probed for a forwarded port"),
    }
}

/// `gangli self-update --from <binary or release folder>`: through the open console (which restarts on it),
/// else here (the gangli of this folder, a service too, restarts on it within 30 s).
pub fn self_update(from: String, json: bool) -> Result<()> {
    let from = std::fs::canonicalize(&from).map(|p| p.display().to_string()).unwrap_or(from);
    let v = ipc::call(IpcOp::SelfUpdate { from })?;
    if json {
        print_json(&v);
    } else if v["updated"].as_bool() == Some(true) {
        println!(
            "updated (was {}): the gangli of this folder restarts on the new binary; the previous one is kept and put back if the new one does not keep running",
            v["version_was"].as_str().unwrap_or("?")
        );
    } else {
        println!("nothing to update");
    }
    Ok(())
}

pub fn term(op: IpcOp, json: bool) -> Result<()> {
    let v = ipc::call(op)?;
    if json {
        print_json(&v);
        return Ok(());
    }
    if let Some(n) = v.get("killed").and_then(|n| n.as_str()) {
        println!("terminal {n} ended");
        return Ok(());
    }
    let t = now();
    let terms = v["terms"].as_array().cloned().unwrap_or_default();
    if terms.is_empty() {
        println!("no persistent terminals: `gangli open <machine> --term <name>` (or log in as user+machine+name)");
    }
    for x in terms {
        println!(
            "{:<16} as {:<12} started {} ago, {} attached",
            x["name"].as_str().unwrap_or(""),
            x["user"].as_str().unwrap_or(""),
            human_ago(t.saturating_sub(x["started"].as_u64().unwrap_or(t))),
            x["attached"]
        );
    }
    Ok(())
}
