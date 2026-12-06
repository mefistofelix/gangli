//! What a node reports about itself (section 8 of docs/ARCHITECTURE.md).

use serde::{Deserialize, Serialize};
use sysinfo::{Disks, Networks, System};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Inventory {
    pub hostname: String,
    pub os: String,
    pub os_version: String,
    pub kernel: String,
    pub arch: String,
    /// `windows`, `linux`, `macos` (picks the release asset for updates).
    #[serde(default)]
    pub platform: String,
    pub cpus: usize,
    pub cpu: String,
    /// Bytes.
    pub mem_total: u64,
    pub mem_avail: u64,
    pub disks: Vec<DiskInfo>,
    /// LAN addresses (no loopback, no link-local).
    pub ips: Vec<String>,
    /// Local accounts a session can be opened as.
    pub users: Vec<String>,
    /// Account the service runs as.
    pub service_user: String,
    /// True when the service runs as root / SYSTEM: any local user is reachable.
    pub full_access: bool,
    /// Seconds.
    pub uptime: u64,
    pub version: String,
    /// The iroh relay the node is reachable at (its home relay), empty if none yet.
    #[serde(default)]
    pub relay: String,
    /// How it reaches the Internet (what decides whether links with it can be direct).
    #[serde(default)]
    pub net: NetInfo,
    /// Runs on mains now (`None`: unknown) and the battery's charge in percent (`None`: no battery).
    #[serde(default)]
    pub on_ac: Option<bool>,
    #[serde(default)]
    pub battery: Option<u8>,
    /// gangli keeps it awake now (a temporary request; its sleep settings are untouched).
    #[serde(default)]
    pub awake: bool,
    /// Who is logged in now (Windows: a session not connected to the screen is marked "(disconnected)").
    #[serde(default)]
    pub logged_in: Vec<String>,
}

/// How a gangli reaches the Internet, as iroh measured it through the relays.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct NetInfo {
    /// UDP works over IPv4 / IPv6.
    pub udp_v4: bool,
    pub udp_v6: bool,
    /// The public IPv4 / IPv6 address and port, as the relays see them.
    pub public_v4: String,
    pub public_v6: String,
    /// The NAT gives another public port for each destination ("symmetric"): direct links then need the
    /// other side to be reachable (a public address, a forwarded port).
    pub nat_varies: Option<bool>,
    /// The local UDP port (IPv4) of its endpoint.
    pub port: u16,
}

impl NetInfo {
    /// One line for people.
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        if !self.udp_v4 && !self.udp_v6 {
            parts.push("no UDP to the Internet (relay only)".to_string());
        }
        if !self.public_v4.is_empty() {
            let nat = match self.nat_varies {
                Some(true) => ", NAT: a port per destination (symmetric)",
                Some(false) => ", NAT: one port for all",
                None => "",
            };
            parts.push(format!("IPv4 {}{nat}", self.public_v4));
        }
        parts.push(if self.public_v6.is_empty() { "no IPv6".to_string() } else { format!("IPv6 {}", self.public_v6) });
        parts.join(" · ")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct DiskInfo {
    pub mount: String,
    pub total: u64,
    pub avail: u64,
}

impl Inventory {
    /// The part that changes rarely (not free memory, free disk, uptime). A node pushes its inventory to
    /// the consoles only when this changes, so an idle node sends nothing.
    pub fn fingerprint(&self) -> String {
        let disks: Vec<(&str, u64)> = self.disks.iter().map(|d| (d.mount.as_str(), d.total)).collect();
        serde_json::json!([
            self.hostname, self.os, self.os_version, self.kernel, self.arch, self.cpus, self.cpu,
            self.mem_total, disks, self.ips, self.users, self.service_user, self.full_access, self.version,
            self.relay,
            // what can change a link (not the public ports, which NATs move around)
            self.net.udp_v4, self.net.udp_v6, self.net.nat_varies, self.net.public_v6.is_empty(),
            self.net.public_v4.rsplit_once(':').map(|(ip, _)| ip),
            // plugged in or not, who is there; the charge only by fifths (and below 10 %), not every percent
            self.on_ac, self.awake, self.logged_in, self.battery.map(|b| if b < 10 { 0 } else { 1 + b / 20 })
        ])
        .to_string()
    }

    /// "Windows 11 Home", "Ubuntu 24.04 LTS", "macOS 15.1": the OS name without repeating it.
    /// The name a console gives a new machine: its host name and, when someone is logged in, that user
    /// ("asuspc-rocar"), so a list of family PCs says whose each one is.
    pub fn default_name(&self) -> String {
        let host = crate::util::short_host(&self.hostname);
        let user = self.logged_in.first().map(|u| u.trim_end_matches(" (disconnected)")).unwrap_or("");
        // "DOMAIN\user", "user@host": the user part.
        let user = user.rsplit('\\').next().unwrap_or(user).split('@').next().unwrap_or(user);
        if user.is_empty() || crate::util::slug(user) == crate::util::slug(host) {
            host.to_string()
        } else {
            format!("{host}-{user}")
        }
    }

    /// Its public (WAN) address without the port: IPv4, else IPv6; empty while not known.
    pub fn wan(&self) -> String {
        let strip = |a: &str| a.parse::<std::net::SocketAddr>().map(|s| s.ip().to_string()).unwrap_or_default();
        let v4 = strip(&self.net.public_v4);
        if v4.is_empty() {
            strip(&self.net.public_v6)
        } else {
            v4
        }
    }

    /// The first user logged in, for lists ("rocar", "rocar (disconnected)").
    pub fn user_label(&self) -> String {
        match self.logged_in.len() {
            0 => String::new(),
            1 => self.logged_in[0].clone(),
            n => format!("{} +{}", self.logged_in[0], n - 1),
        }
    }

    /// "plugged in", "on battery, 63 %", "plugged in, 100 %"; empty when unknown.
    pub fn power_label(&self) -> String {
        let src = match self.on_ac {
            Some(true) => "plugged in",
            Some(false) => "on battery",
            None if self.battery.is_some() => "battery",
            None => "",
        };
        let mut parts = vec![];
        match self.battery {
            Some(b) => parts.push(format!("{src}, {b} %")),
            None if !src.is_empty() => parts.push(src.to_string()),
            None => {}
        }
        if self.awake {
            parts.push("kept awake".to_string());
        }
        parts.join(" · ")
    }

    pub fn os_label(&self) -> String {
        let v = self.os_version.trim();
        // sysinfo says "Darwin" for the system and "macOS 15.1 Sequoia" for the version.
        if self.os == "Darwin" && !v.is_empty() {
            return v.to_string();
        }
        if v.is_empty() {
            self.os.clone()
        } else if v.to_lowercase().contains(&self.os.to_lowercase()) || self.os.is_empty() {
            v.to_string()
        } else {
            format!("{} {v}", self.os)
        }
    }
}

/// sysinfo returns `Result` or `Option` depending on the function and version; accept both.
trait Lenient<T> {
    fn lenient(self) -> T;
}
impl Lenient<String> for Option<String> {
    fn lenient(self) -> String {
        self.unwrap_or_default()
    }
}
impl<E> Lenient<String> for Result<String, E> {
    fn lenient(self) -> String {
        self.unwrap_or_default()
    }
}
impl Lenient<String> for String {
    fn lenient(self) -> String {
        self
    }
}
impl Lenient<u64> for u64 {
    fn lenient(self) -> u64 {
        self
    }
}
impl<E> Lenient<u64> for Result<u64, E> {
    fn lenient(self) -> u64 {
        self.unwrap_or(0)
    }
}

pub fn collect() -> Inventory {
    let mut inv = Inventory {
        hostname: System::host_name().lenient(),
        os: System::name().lenient(),
        os_version: System::long_os_version().lenient(),
        kernel: System::kernel_version().lenient(),
        arch: std::env::consts::ARCH.to_string(),
        platform: std::env::consts::OS.to_string(),
        uptime: System::uptime().lenient(),
        version: crate::build_version(),
        full_access: crate::elevate::is_root(),
        service_user: service_user(),
        users: local_users(),
        logged_in: crate::proc::logged_in(),
        ..Default::default()
    };
    (inv.on_ac, inv.battery) = crate::power::source();
    inv.awake = crate::power::held();
    // Android's host name is "localhost": the app gives the device's name (Settings, else the model).
    if cfg!(target_os = "android") {
        if let Ok(n) = std::env::var("GANGLI_DEVICE_NAME") {
            inv.hostname = n;
        }
    }
    if inv.hostname.is_empty() {
        inv.hostname = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "node".into());
    }

    // Memory and CPUs only: no walk of every process (slow, and on Android it reaches syscalls the app
    // sandbox forbids).
    if let Ok(mut sys) = System::new() {
        sys.refresh_memory();
        sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
        inv.mem_total = sys.total_memory();
        inv.mem_avail = sys.available_memory();
        inv.cpus = sys.cpus().len();
        inv.cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    }

    if let Ok(disks) = Disks::new_with_refreshed_list() {
        for d in disks.iter() {
            if d.total_space() == 0 {
                continue;
            }
            let mount = d.mount_point().to_string_lossy().to_string();
            if !useful_mount(&mount) || inv.disks.iter().any(|x| x.mount == mount) {
                continue;
            }
            // Bind mounts of one file system (same size, same free space): the first one says it all.
            if inv.disks.iter().any(|x| x.total == d.total_space() && x.avail == d.available_space()) {
                continue;
            }
            inv.disks.push(DiskInfo { mount, total: d.total_space(), avail: d.available_space() });
        }
    }

    if let Ok(nets) = Networks::new_with_refreshed_list() {
        for (name, data) in nets.iter() {
            // The loopback interface can carry extra addresses (WSL puts 10.255.255.254 there).
            let n = name.to_string_lossy();
            if n == "lo" || n.starts_with("lo0") {
                continue;
            }
            for n in data.ip_networks().iter() {
                let a = n.addr;
                let skip = a.is_loopback()
                    || a.is_unspecified()
                    || match a {
                        std::net::IpAddr::V4(v4) => v4.is_link_local(),
                        std::net::IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) == 0xfe80,
                    };
                let s = a.to_string();
                if !skip && !inv.ips.contains(&s) {
                    inv.ips.push(s);
                }
            }
        }
        // Home-network IPv4 first (what people type), then other IPv4, then IPv6.
        inv.ips.sort_by_key(|s| match s.parse::<std::net::IpAddr>() {
            Ok(std::net::IpAddr::V4(v)) if v.octets()[0] == 192 && v.octets()[1] == 168 => 0,
            Ok(std::net::IpAddr::V4(v)) if v.is_private() => 1,
            Ok(std::net::IpAddr::V4(_)) => 2,
            _ => 3,
        });
    }
    inv
}

/// Disks a person cares about: not the system's pseudo or bind mounts (containers, WSL, snaps, files).
fn useful_mount(mount: &str) -> bool {
    if cfg!(windows) {
        return true;
    }
    const SKIP: [&str; 10] = ["/proc", "/sys", "/dev", "/run", "/snap", "/boot/efi", "/usr/lib/", "/mnt/wslg", "/var/lib/docker", "/private/var/vm"];
    mount == "/" || (!SKIP.iter().any(|p| mount.starts_with(p)) && std::path::Path::new(mount).is_dir())
}

fn service_user() -> String {
    #[cfg(windows)]
    {
        std::env::var("USERNAME").unwrap_or_else(|_| "SYSTEM".into())
    }
    #[cfg(unix)]
    {
        if crate::elevate::is_root() {
            "root".into()
        } else {
            std::env::var("USER").unwrap_or_default()
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn local_users() -> Vec<String> {
    // Real login accounts: root and uid >= 1000 with a real shell.
    let Ok(passwd) = std::fs::read_to_string("/etc/passwd") else { return vec![] };
    let mut out = vec![];
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() < 7 {
            continue;
        }
        let uid: u32 = f[2].parse().unwrap_or(u32::MAX);
        let shell = f[6];
        let login = !(shell.ends_with("nologin") || shell.ends_with("false") || shell.is_empty());
        if (uid == 0 || (1000..65534).contains(&uid)) && login {
            out.push(f[0].to_string());
        }
    }
    out
}

#[cfg(any(windows, target_os = "macos"))]
fn local_users() -> Vec<String> {
    let skip = ["DefaultAccount", "WDAGUtilityAccount", "Guest", "nobody", "daemon"];
    let Ok(users) = sysinfo::Users::new_with_refreshed_list() else { return vec![] };
    let mut out: Vec<String> = users
        .iter()
        .map(|u| u.name().to_string())
        .filter(|n| !n.starts_with('_') && !skip.contains(&n.as_str()))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_names() {
        let mut inv = Inventory { hostname: "ASUSPC.local".into(), ..Default::default() };
        assert_eq!(inv.default_name(), "ASUSPC");
        inv.logged_in = vec!["rocar (disconnected)".into()];
        assert_eq!(inv.default_name(), "ASUSPC-rocar");
        inv.logged_in = vec![r"WORK\anna".into(), "bob".into()];
        assert_eq!(inv.default_name(), "ASUSPC-anna");
        assert_eq!(inv.user_label(), r"WORK\anna +1");
        inv.logged_in = vec!["asuspc".into()];
        assert_eq!(inv.default_name(), "ASUSPC");
        assert_eq!(inv.wan(), "");
        inv.net.public_v6 = "[2a02:b023::1]:4000".into();
        assert_eq!(inv.wan(), "2a02:b023::1");
        inv.net.public_v4 = "151.42.197.219:63896".into();
        assert_eq!(inv.wan(), "151.42.197.219");
    }
}
