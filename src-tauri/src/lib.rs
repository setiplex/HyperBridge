use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::{
    fs,
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_tungstenite::{accept_async, tungstenite::Message};

mod pxe_windows;
mod fire_tv;
static PXE_SERVER: Mutex<Option<pxe_windows::Server>> = Mutex::new(None);

#[tauri::command]
async fn discover_pxe_clients() -> Result<Vec<String>, String> {
    if pxe_server_running()? {
        let since = std::time::Instant::now();
        while since.elapsed() < std::time::Duration::from_secs(120) && pxe_server_running()? {
            if let Some(mac) = pxe_windows::recent_client(since) {
                return Ok(vec![mac]);
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(|| {
        use std::{collections::BTreeSet, net::UdpSocket, time::{Duration, Instant}};
        let socket = UdpSocket::bind("0.0.0.0:67")
            .map_err(|error| format!("Could not listen on UDP 67: {error}. Stop the PXE server or other local DHCP service and retry."))?;
        socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut last_detection = None;
        let mut clients = BTreeSet::new();
        let mut packet = [0u8; 4096];
        while Instant::now() < deadline {
            if last_detection.is_some_and(|time: Instant| time.elapsed() >= Duration::from_secs(2)) {
                break;
            }
            let size = match socket.recv_from(&mut packet) {
                Ok((size, _)) => size,
                Err(error) if matches!(error.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => continue,
                Err(error) => return Err(error.to_string()),
            };
            if size < 240 || packet[..3] != [1, 1, 6] || packet[236..240] != [99, 130, 83, 99] {
                continue;
            }
            let mut options = &packet[240..size];
            let mut pxe = false;
            let mut uefi = false;
            while let Some((&code, rest)) = options.split_first() {
                options = rest;
                if code == 255 { break; }
                if code == 0 { continue; }
                let Some((&length, data)) = options.split_first() else { break };
                let Some(value) = data.get(..usize::from(length)) else { break };
                options = &data[value.len()..];
                if code == 60 && value.starts_with(b"PXEClient") {
                    pxe = true;
                    uefi |= value.starts_with(b"PXEClient:Arch:00007")
                        || value.starts_with(b"PXEClient:Arch:00009");
                }
                if code == 93 && value.chunks_exact(2).any(|arch| matches!(arch, [0, 7] | [0, 9])) { uefi = true; }
            }
            if pxe && uefi && packet[28..34].iter().any(|&byte| byte != 0) {
                if clients.insert(packet[28..34].iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")) {
                    last_detection = Some(Instant::now());
                }
            }
        }
        Ok(clients.into_iter().collect())
    }).await.map_err(|error| error.to_string())?
}

async fn prepare_pxe_installer(address: String, directory: String, iso: String, archive: String) -> Result<String, String> {
    let ip = address.parse::<std::net::Ipv4Addr>().map_err(|_| "Enter the server's LAN IPv4 address.")?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        return prepare_windows_pxe(ip, &directory, &iso, &archive);
        #[cfg(not(windows))]
        {
        let mut command = if cfg!(windows) {
            let mut wsl = Command::new("wsl.exe");
            wsl.args(["--cd", &directory, "--user", "root", "--exec", "bash"]);
            wsl
        } else {
            let mut bash = Command::new("bash");
            bash.current_dir(&directory);
            bash
        };
        command.args(["-c", include_str!("../../resources/workbench-pxe.sh"), "prepare-pxe"])
            .arg(format!("http://{ip}:8080"))
            .args([iso, archive])
            .stdin(Stdio::null());
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let output = command.output().map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(directory)
        } else {
            let detail = String::from_utf8_lossy(&output.stderr).replace('\0', "");
            let stdout = String::from_utf8_lossy(&output.stdout).replace('\0', "");
            Err(format!("Installer preparation failed ({}). {} {}", output.status, detail.trim(), stdout.trim()))
        }
        }
    }).await.map_err(|error| error.to_string())?
}

#[cfg(windows)]
fn prepare_windows_pxe(ip: std::net::Ipv4Addr, directory: &str, iso: &str, archive: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let directory = Path::new(directory);
    let script = include_str!("../../resources/workbench-pxe.sh").replace("\r\n", "\n");
    let template = |name: &str| -> Result<String, String> {
        script.split_once(&format!("cat > {name} <<EOF\n"))
            .and_then(|(_, text)| text.split_once("\nEOF"))
            .map(|(body, _)| format!("{body}\n"))
            .ok_or_else(|| format!("Missing embedded template: {name}"))
    };
    let run_tar = |args: &[&str]| {
        Command::new("tar.exe").args(args).creation_flags(0x08000000)
            .output().map_err(|e| e.to_string())
    };
    let listing = run_tar(&["-tzf", archive])?;
    if !listing.status.success() || !String::from_utf8_lossy(&listing.stdout).lines().any(|line| {
        line.trim_start_matches("./") == "tools/setup-linux-kiosk.sh"
    }) {
        return Err("Choose a WorkBench source archive with tools/setup-linux-kiosk.sh at its root.".into());
    }
    let extract = |name: &str| -> Result<Vec<u8>, String> {
        for entry in [format!("casper/{name}"), format!("./casper/{name}")] {
            let output = run_tar(&["-xOf", iso, &entry])?;
            if output.status.success() && !output.stdout.is_empty() { return Ok(output.stdout); }
        }
        Err(format!("Ubuntu ISO is missing casper/{name}."))
    };
    let base = format!("http://{ip}:8080");
    let kernel = extract("vmlinuz")?;
    let initrd = extract("initrd")?;
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(archive).map_err(|e| e.to_string())?, &mut hash)
        .map_err(|e| e.to_string())?;
    let digest = format!("{:x}", hash.finalize());
    let metadata = template("meta-data")?;
    let user_data = template("user-data")?.replace("$base", &base).replace("$digest", &digest).replace("\\$", "$");
    let boot = template("boot.ipxe")?.replace("$base", &base);
    let mut attempt = 1;
    let destination = loop {
        let name = if attempt == 1 { "workbench-pxe".to_string() } else { format!("workbench-pxe-{attempt}") };
        let candidate = directory.join(name);
        match fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => attempt += 1,
            Err(error) => return Err(error.to_string()),
        }
    };
    fs::write(destination.join("vmlinuz"), kernel).map_err(|e| e.to_string())?;
    fs::write(destination.join("initrd"), initrd).map_err(|e| e.to_string())?;
    fs::copy(iso, destination.join("ubuntu.iso")).map_err(|e| e.to_string())?;
    fs::copy(archive, destination.join("workbench.tar.gz")).map_err(|e| e.to_string())?;
    fs::write(destination.join("meta-data"), metadata).map_err(|e| e.to_string())?;
    let direct_config = user_data.split_once('\n').ok_or("Invalid installer template")?.1;
    fs::write(destination.join("autoinstall.yaml"), direct_config).map_err(|e| e.to_string())?;
    let staged_config = direct_config.lines().map(|line| format!("      {line}\n")).collect::<String>();
    let user_data = format!("{user_data}write_files:\n  - path: /autoinstall.yaml\n    permissions: '0600'\n    content: |\n{staged_config}");
    fs::write(destination.join("install-config-hook"), template("install-config-hook")?.replace("\\$", "$")).map_err(|e| e.to_string())?;
    fs::write(destination.join("user-data"), user_data).map_err(|e| e.to_string())?;
    fs::write(destination.join("boot.ipxe"), boot).map_err(|e| e.to_string())?;
    Ok(destination.display().to_string())
}

#[tauri::command]
async fn prepare_and_start_pxe(address: String, mac: String, directory: String, loader: String, iso: String, archive: String) -> Result<(), String> {
    let ip: std::net::Ipv4Addr = address.trim().parse().map_err(|_| "Enter the Windows LAN IPv4 address.")?;
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() || ip.is_broadcast() {
        return Err("Enter the Windows LAN IPv4 address.".into());
    }
    let mac: [u8; 6] = mac.trim().split([':', '-']).map(|part| u8::from_str_radix(part, 16))
        .collect::<Result<Vec<_>, _>>().ok().and_then(|bytes| bytes.try_into().ok())
        .filter(|bytes: &[u8; 6]| *bytes != [0; 6] && bytes[0] & 1 == 0)
        .ok_or("Enter the OptiPlex wired MAC address.")?;
    if pxe_server_running()? { return Err("Stop the running PXE server first.".into()); }
    let expected = format!("kernel http://{ip}:8080/vmlinuz ");
    let iso_size = fs::metadata(&iso).map_err(|e| format!("Ubuntu ISO: {e}"))?.len();
    let archive_size = fs::metadata(&archive).map_err(|e| format!("WorkBench archive: {e}"))?.len();
    let existing = fs::read_dir(&directory).map_err(|e| format!("Installer output folder: {e}"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            (name == "workbench-pxe" || name.strip_prefix("workbench-pxe-").is_some_and(|suffix| suffix.parse::<usize>().is_ok()))
            && fs::read_to_string(path.join("boot.ipxe")).is_ok_and(|boot| boot.contains(&expected) && boot.contains("cloud-config-url=") && boot.contains("iso-url=") && !boot.contains("ds=nocloud"))
                && fs::read_to_string(path.join("user-data")).is_ok_and(|config| config.contains("WorkBench password encoding revision 2") && config.contains("username: wbadmin") && config.contains("/run/workbench-source.tar.gz") && config.contains("status/nvme-selected") && config.contains("interactive-sections: []") && config.contains("/dev/workbench-unverified-nvme") && config.contains("WorkBench administrator layout could not be assigned.") && config.contains("90-workbench-ready.conf") && config.contains("workbench-first-boot.service") && config.contains("usermod -aG render workbench-kiosk") && config.contains("export WORKBENCH_ROOT=/home/workbench-kiosk/WorkBench") && config.contains("fallback: offline-install") && config.contains("optional: true") && !config.contains("ubuntu-pro:"))
                && fs::read_to_string(path.join("user-data")).is_ok_and(|config| config.contains("status/workbench-ready/MAC"))
                && ["vmlinuz", "initrd", "meta-data", "user-data"].iter().all(|file| fs::metadata(path.join(file)).is_ok_and(|meta| meta.is_file() && meta.len() > 0))
                && fs::metadata(path.join("ubuntu.iso")).is_ok_and(|meta| meta.is_file() && meta.len() == iso_size)
                && fs::metadata(path.join("workbench.tar.gz")).is_ok_and(|meta| meta.is_file() && meta.len() == archive_size)
        });
    let prepared = if let Some(existing) = existing {
        existing
    } else {
        PathBuf::from(prepare_pxe_installer(address, directory, iso, archive).await?)
    };
    let mut server = PXE_SERVER.lock().map_err(|e| e.to_string())?;
    if server.is_some() { return Err("The PXE server is already running.".into()); }
    *server = Some(pxe_windows::start(ip, mac, prepared, loader.into()).map_err(|e| format!("Could not start PXE server on {ip}: {e}"))?);
    Ok(())
}

#[tauri::command]
fn stop_pxe_server() -> Result<(), String> {
    PXE_SERVER.lock().map_err(|e| e.to_string())?.take();
    Ok(())
}

#[tauri::command]
fn pxe_server_running() -> Result<bool, String> {
    Ok(PXE_SERVER.lock().map_err(|e| e.to_string())?.is_some())
}

#[tauri::command]
fn pxe_server_progress() -> Result<String, String> {
    let server = PXE_SERVER.lock().map_err(|e| e.to_string())?;
    Ok(server.as_ref().map(|server| server.progress()).unwrap_or_default().to_string())
}

#[tauri::command]
fn pxe_workbench_address(mac: String) -> Option<std::net::Ipv4Addr> {
    let mac = mac.replace([':', '-'], "").to_ascii_lowercase();
    pxe_windows::workbench_ready(&mac)
}

#[derive(Clone, Deserialize, Serialize)]
struct Connection {
    host: String,
    port: u16,
    username: String,
    password: String,
    expected_fingerprint: String,
}
#[derive(Deserialize)]
struct ProvisionConfig {
    connection: Connection,
    iso_path: String,
    vm_name: String,
    template_uuid: String,
    storage_uuid: String,
    network_uuid: String,
    firmware: String,
    vcpus: u32,
    memory_gib: u64,
    disk_gib: u64,
    auto_start: bool,
    secure_boot: bool,
    vtpm: bool,
}
#[derive(Deserialize)]
struct GuestUserConfig {
    vm_uuid: String,
    vm_name: String,
    os: String,
    guest_host: String,
    guest_port: u16,
    admin_username: String,
    admin_password: String,
    username: String,
    password: String,
    administrator: bool,
}
#[derive(Clone, Deserialize, Serialize)]
struct OmniRigGuest {
    host: String,
    port: u16,
    username: String,
    password: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InventoryItem {
    uuid: String,
    name: String,
    power_state: String,
    address: String,
}
#[derive(Serialize)]
struct Inventory {
    templates: Vec<InventoryItem>,
    storage: Vec<InventoryItem>,
    networks: Vec<InventoryItem>,
    vms: Vec<InventoryItem>,
}
#[derive(Serialize)]
struct ConnectionResponse {
    hostname: String,
    fingerprint: String,
    inventory: Inventory,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveredConnectionResponse {
    connection: Connection,
    response: ConnectionResponse,
    address_changed: bool,
}
#[derive(Serialize)]
struct ProvisionResponse {
    vm_uuid: String,
    vm_name: String,
    started: bool,
}
#[derive(Serialize)]
struct ConsoleProxyResponse {
    port: u16,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OmniRigAddonResponse {
    message: String,
    url: String,
    auth_url: String,
}
#[derive(Serialize)]
struct GpuPassthroughResponse {
    message: String,
    assigned: bool,
    reboot_required: bool,
}
#[derive(Serialize)]
struct DashboardStats {
    pools: u64,
    hosts: u64,
    vms: u64,
    ram_used: Option<u64>,
    ram_total: u64,
    cpu_percent: f64,
    cpu_count: u64,
    storage_used: u64,
    storage_total: u64,
    storage_activity: Option<f64>,
    guest_telemetry: bool,
    running_vms: Option<u64>,
    alarms: Option<u64>,
    tasks: Option<u64>,
}
struct GuestTelemetry {
    memory_total: u64,
    memory_used: u64,
    storage_total: u64,
    storage_used: u64,
}
#[derive(Serialize)]
struct UsbDevice {
    pusb_uuid: String,
    description: String,
    vendor: String,
    product: String,
    serial: String,
    enabled: bool,
    attached: bool,
    assigned_vm: String,
    assigned_vm_uuid: String,
    path: String,
    speed_mbps: f64,
    controller: String,
    direct_supported: bool,
}
#[derive(Serialize)]
struct UsbController {
    pci_id: String,
    driver: String,
    owner: String,
    owner_uuid: String,
    attachment_status: String,
}
#[derive(Serialize)]
struct LiveUsbDevice {
    identity: String,
    vendor: String,
    product: String,
    serial: String,
    path: String,
    speed_mbps: f64,
    controller: String,
}
#[derive(Clone, Serialize)]
struct Progress {
    percent: u8,
    message: String,
}

struct Ssh {
    c: Connection,
    askpass: PathBuf,
    known_hosts: PathBuf,
}
static SSH_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);
// XCP-ng may drop simultaneous password-authentication handshakes without an
// SSH diagnostic. HyperBridge's dashboard and modal requests share one host,
// so launch one SSH/SCP child at a time instead of racing the server's sshd.
static SSH_PROCESS_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static OMNIRIG_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);
impl Drop for Ssh {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.askpass);
    }
}
impl Ssh {
    fn new(c: Connection) -> Result<Self, String> {
        let d = std::env::temp_dir().join("xcp-core");
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let askpass = d.join(format!(
            "askpass-{}-{}.cmd",
            std::process::id(),
            SSH_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&askpass,"@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e|e.to_string())?;
        Ok(Self {
            c,
            askpass,
            known_hosts: d.join("known_hosts"),
        })
    }
    fn base(&self, flag: &str) -> Vec<String> {
        vec![
            flag.into(),
            self.c.port.to_string(),
            "-o".into(),
            "ConnectTimeout=8".into(),
            "-o".into(),
            "StrictHostKeyChecking=accept-new".into(),
            "-o".into(),
            format!("UserKnownHostsFile={}", self.known_hosts.display()),
            "-o".into(),
            "PreferredAuthentications=password".into(),
            "-o".into(),
            "PubkeyAuthentication=no".into(),
        ]
    }
    fn output(&self, program: &str, args: &[String]) -> Result<std::process::Output, String> {
        let _guard = SSH_PROCESS_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .map_err(|_| "HyperBridge's SSH request lock is unavailable.".to_string())?;
        let mut x = Command::new(program);
        x.args(args)
            .env("SSH_ASKPASS", &self.askpass)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("DISPLAY", "xcp-core")
            .env("XCP_CORE_PASSWORD", &self.c.password)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        x.creation_flags(0x08000000);
        x.output()
            .map_err(|e| format!("Cannot start {program}: {e}"))
    }
    fn exec(&self, cmd: &str) -> Result<String, String> {
        let mut a = self.base("-p");
        a.push(format!("{}@{}", self.c.username, self.c.host));
        a.push(cmd.into());
        let o = self.output("ssh.exe", &a)?;
        if !o.status.success() {
            let stderr = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let detail = if !stderr.is_empty() {
                stderr
            } else if !stdout.is_empty() {
                stdout
            } else {
                format!("ssh.exe exited with code {} without an error message while connecting to {}:{}", o.status.code().unwrap_or(-1), self.c.host, self.c.port)
            };
            let lower = detail.to_ascii_lowercase();
            if lower.contains("calling connect") || lower.contains("xapi") || lower.contains("xen-api") {
                return Err(format!("XCP management service failed: {detail}"));
            }
            return Err(format!("SSH failed: {detail}"));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().into())
    }
    fn exec_retry(&self, cmd: &str) -> Result<String, String> {
        match self.exec(cmd) {
            Ok(output) => Ok(output),
            Err(first) => {
                std::thread::sleep(std::time::Duration::from_millis(650));
                self.exec(cmd).map_err(|second| {
                    format!("SSH command failed twice. First attempt: {first}. Retry: {second}")
                })
            }
        }
    }
    fn ensure_xapi(&self) -> Result<(), String> {
        // Wait briefly for an ordinary XAPI startup before intervening. If it
        // remains unavailable, restart the XCP-ng management toolstack once.
        // xe-toolstack-restart does not stop or restart guest VMs.
        let script = r#"for i in 1 2 3; do
  xe host-list --minimal >/dev/null 2>&1 && { echo '__HB_XAPI_READY__'; exit 0; }
  sleep 2
done
command -v xe-toolstack-restart >/dev/null 2>&1 || { echo 'XAPI is unavailable and xe-toolstack-restart is not installed.' >&2; exit 75; }
echo '__HB_XAPI_RECOVERING__'
xe-toolstack-restart >/tmp/hyperbridge-toolstack-restart.log 2>&1 || true
if command -v xapi-wait-init-complete >/dev/null 2>&1; then
  xapi-wait-init-complete 60 >/dev/null 2>&1 || true
else
  i=0
  while [ $i -lt 20 ]; do
    xe host-list --minimal >/dev/null 2>&1 && { echo '__HB_XAPI_RECOVERED__'; exit 0; }
    sleep 3
    i=$((i+1))
  done
fi
xe host-list --minimal >/dev/null 2>&1 && { echo '__HB_XAPI_RECOVERED__'; exit 0; }
echo 'XAPI did not become ready after one toolstack restart and a 60-second wait.' >&2
[ -f /tmp/hyperbridge-toolstack-restart.log ] && tail -n 20 /tmp/hyperbridge-toolstack-restart.log >&2
exit 75"#;
        self.exec(script).map(|_| ())
    }
    fn ensure_virtual_disk_service(&self) -> Result<(), String> {
        let script = r#"tapctl=$(command -v tap-ctl 2>/dev/null || true)
[ -z "$tapctl" ] && [ -x /usr/sbin/tap-ctl ] && tapctl=/usr/sbin/tap-ctl
if [ -z "$tapctl" ]; then
  xe sr-list --minimal >/dev/null 2>&1 && xe pbd-list currently-attached=true --minimal >/dev/null 2>&1 && exit 0
  echo 'tap-ctl is unavailable and XCP storage inventory could not be read.' >&2
  exit 76
fi
for seconds in 12 20; do
  timeout "$seconds" "$tapctl" list >/dev/null 2>&1 && exit 0
  status=$?
  if [ "$status" -ne 124 ]; then
    xe sr-list --minimal >/dev/null 2>&1 && xe pbd-list currently-attached=true --minimal >/dev/null 2>&1 && exit 0
    echo "tap-ctl failed with exit code $status and XCP storage inventory could not be read." >&2
    exit 76
  fi
  sleep 2
done
echo 'tap-ctl timed out twice (12 seconds, then 20 seconds).' >&2
exit 74"#;
        self.exec(script).map(|_| ()).map_err(|error| {
            let lower = error.to_ascii_lowercase();
            if lower.contains("timed out twice") {
                "XCP-ng's virtual-disk service timed out twice. No VM was created. Restart the XCP-ng host, then retry VM Setup.".to_string()
            } else {
                format!("XCP-ng storage validation failed before VM creation. No VM was created. {error}")
            }
        })
    }
    fn exec_allow_disconnect(&self, cmd: &str) -> Result<String, String> {
        let mut a = self.base("-p");
        a.push(format!("{}@{}", self.c.username, self.c.host));
        a.push(cmd.into());
        let o = self.output("ssh.exe", &a)?;
        let stderr = String::from_utf8_lossy(&o.stderr);
        let lower = stderr.to_ascii_lowercase();
        if !o.status.success()
            && !lower.contains("connection closed")
            && !lower.contains("closed by remote host")
            && !lower.contains("connection reset")
            && !lower.contains("broken pipe")
            && !lower.contains("connection aborted")
        {
            return Err(format!("SSH failed: {}", stderr.trim()));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().into())
    }
    fn exec_allow_disconnect_retry(&self, cmd: &str) -> Result<String, String> {
        match self.exec_allow_disconnect(cmd) {
            Ok(output) => Ok(output),
            Err(first) => {
                std::thread::sleep(std::time::Duration::from_millis(650));
                self.exec_allow_disconnect(cmd).map_err(|second| {
                    format!("Final host power command failed twice. First attempt: {first}. Retry: {second}")
                })
            }
        }
    }
    fn upload(&self, local: &str, remote: &str) -> Result<(), String> {
        let mut a = self.base("-P");
        a.push(local.into());
        a.push(format!("{}@{}:{}", self.c.username, self.c.host, remote));
        let o = self.output("scp.exe", &a)?;
        if !o.status.success() {
            return Err(format!(
                "Upload failed: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ));
        }
        Ok(())
    }
    fn fingerprint(&self) -> Result<String, String> {
        let mut x = Command::new("ssh-keygen.exe");
        x.args([
            "-lf",
            self.known_hosts
                .to_str()
                .ok_or("Invalid known-hosts path")?,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        x.creation_flags(0x08000000);
        let o = x.output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).trim().into());
        }
        Ok(String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .find(|v| v.starts_with("SHA256:"))
            .unwrap_or("verified")
            .into())
    }
}
fn q(v: &str) -> String {
    format!("'{}'", v.replace('\'', "'\\''"))
}
fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
fn xml(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn both16(buf: &mut [u8], o: usize, v: u16) {
    buf[o..o + 2].copy_from_slice(&v.to_le_bytes());
    buf[o + 2..o + 4].copy_from_slice(&v.to_be_bytes())
}
fn both32(buf: &mut [u8], o: usize, v: u32) {
    buf[o..o + 4].copy_from_slice(&v.to_le_bytes());
    buf[o + 4..o + 8].copy_from_slice(&v.to_be_bytes())
}
fn dir_record(extent: u32, size: u32, flags: u8, name: &[u8]) -> Vec<u8> {
    let pad = if name.len() % 2 == 0 { 1 } else { 0 };
    let mut r = vec![0u8; 33 + name.len() + pad];
    r[0] = r.len() as u8;
    both32(&mut r, 2, extent);
    both32(&mut r, 10, size);
    r[18..25].copy_from_slice(&[126, 1, 1, 0, 0, 0, 0]);
    r[25] = flags;
    both16(&mut r, 28, 1);
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
    r
}
fn make_answer_iso(path: &Path, data: &[u8]) -> Result<(), String> {
    const S: usize = 2048;
    let file_sector = 21u32;
    let file_sectors = (data.len() + S - 1) / S;
    let sectors = file_sector as usize + file_sectors.max(1);
    let mut iso = vec![0u8; sectors * S];
    let root_size = S as u32;
    let pvd = &mut iso[16 * S..17 * S];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[8..40].fill(b' ');
    pvd[40..72].fill(b' ');
    pvd[40..50].copy_from_slice(b"XCP_ANSWER");
    both32(pvd, 80, sectors as u32);
    both16(pvd, 120, 1);
    both16(pvd, 124, 1);
    both16(pvd, 128, S as u16);
    both32(pvd, 132, 10);
    pvd[140..144].copy_from_slice(&18u32.to_le_bytes());
    pvd[148..152].copy_from_slice(&19u32.to_be_bytes());
    let root = dir_record(20, root_size, 2, &[0]);
    pvd[156..156 + root.len()].copy_from_slice(&root);
    for o in [813usize, 830, 847, 864] {
        pvd[o..o + 16].copy_from_slice(b"2026091700000000");
        pvd[o + 16] = 0;
    }
    pvd[881] = 1;
    let term = &mut iso[17 * S..18 * S];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;
    let pt = &mut iso[18 * S..19 * S];
    pt[0] = 1;
    pt[1] = 0;
    pt[2..6].copy_from_slice(&20u32.to_le_bytes());
    pt[6..8].copy_from_slice(&1u16.to_le_bytes());
    pt[8] = 0;
    let ptm = &mut iso[19 * S..20 * S];
    ptm[0] = 1;
    ptm[1] = 0;
    ptm[2..6].copy_from_slice(&20u32.to_be_bytes());
    ptm[6..8].copy_from_slice(&1u16.to_be_bytes());
    ptm[8] = 0;
    let directory = &mut iso[20 * S..21 * S];
    let dot = dir_record(20, root_size, 2, &[0]);
    let dotdot = dir_record(20, root_size, 2, &[1]);
    let file = dir_record(file_sector, data.len() as u32, 0, b"AUTOUNATTEND.XML;1");
    let mut o = 0;
    for r in [&dot, &dotdot, &file] {
        directory[o..o + r.len()].copy_from_slice(r);
        o += r.len();
    }
    iso[file_sector as usize * S..file_sector as usize * S + data.len()].copy_from_slice(data);
    fs::write(path, iso).map_err(|e| format!("Cannot create unattended ISO: {e}"))
}
fn parse(s: &str) -> Vec<InventoryItem> {
    s.lines()
        .filter_map(|l| {
            let mut p = l.splitn(2, '|');
            let u = p.next()?.trim();
            let n = p.next()?.trim();
            if u.is_empty() || n.is_empty() {
                None
            } else {
                Some(InventoryItem {
                    uuid: u.into(),
                    name: n.into(),
                    power_state: String::new(),
                    address: String::new(),
                })
            }
        })
        .collect()
}
fn ids(s: &str) -> Vec<&str> {
    s.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect()
}
fn number(s: &str) -> u64 {
    s.trim().parse().unwrap_or(0)
}
fn average_percent(s: &str) -> f64 {
    let values: Vec<f64> = s
        .split(|c| c == ',' || c == ';')
        .filter_map(|part| part.rsplit(':').next()?.trim().parse::<f64>().ok())
        .collect();
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64 * 100.0
    }
}
fn vm_ipv4(networks: &str) -> Option<String> {
    networks.split(';').find_map(|entry| {
        let (key, value) = entry.split_once(':')?;
        let address = value.trim();
        (key.trim() == "0/ip" && !address.is_empty()).then(|| address.to_string())
    })
}
fn collect_guest_telemetry(
    vm_name: &str,
    requested_address: &str,
    requested_username: &str,
) -> Option<GuestTelemetry> {
    let windows = vm_name.to_ascii_lowercase().contains("windows");
    let address = if requested_address.trim().is_empty() {
        if windows {
            "192.0.2.31"
        } else {
            "192.0.2.88"
        }
    } else {
        requested_address.trim()
    };
    let mut usernames = Vec::new();
    if !requested_username.trim().is_empty() {
        usernames.push(requested_username.trim().to_string());
    }
    for fallback in if windows {
        ["AI2", "XCPUser"]
    } else {
        ["jon", "ubuntu"]
    } {
        if !usernames
            .iter()
            .any(|value| value.eq_ignore_ascii_case(fallback))
        {
            usernames.push(fallback.to_string());
        }
    }
    let profile = PathBuf::from(std::env::var_os("USERPROFILE")?);
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let keys = if windows {
        vec![
            profile.join(".ssh").join("computer_bridge_ed25519"),
            local
                .join("HyperBridge")
                .join("OmniRig")
                .join("windows11ai_ed25519"),
        ]
    } else {
        vec![
            local
                .join("HyperBridge")
                .join("OmniRig")
                .join("windows11ai_ed25519"),
            profile.join(".ssh").join("computer_bridge_ed25519"),
        ]
    };
    let command = if windows {
        let script = "$os=Get-CimInstance Win32_OperatingSystem;$d=Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='C:'\";$mt=[uint64]$os.TotalVisibleMemorySize*1024;$mu=[uint64]($os.TotalVisibleMemorySize-$os.FreePhysicalMemory)*1024;$dt=[uint64]$d.Size;$du=[uint64]($d.Size-$d.FreeSpace);[Console]::Out.Write(\"$mt|$mu|$dt|$du\")";
        let encoded: Vec<u8> = script
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        format!(
            "powershell.exe -NoProfile -NonInteractive -EncodedCommand {}",
            b64(&encoded)
        )
    } else {
        "awk '/MemTotal:/{t=$2*1024}/MemAvailable:/{a=$2*1024}END{printf \"%.0f|%.0f|\",t,t-a}' /proc/meminfo; df -B1 --output=size,used / | tail -1 | awk '{printf \"%s|%s\",$1,$2}'".to_string()
    };
    for key in keys.into_iter().filter(|path| path.is_file()) {
        for username in &usernames {
            let mut process = Command::new("ssh.exe");
            process
                .args([
                    "-p",
                    "22",
                    "-i",
                    &key.to_string_lossy(),
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=4",
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    "-o",
                    "LogLevel=ERROR",
                    &format!("{username}@{address}"),
                    &command,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            #[cfg(windows)]
            process.creation_flags(0x08000000);
            let output = process.output().ok()?;
            if !output.status.success() {
                continue;
            }
            let values: Vec<u64> = String::from_utf8_lossy(&output.stdout)
                .trim()
                .split('|')
                .filter_map(|value| value.trim().parse().ok())
                .collect();
            if values.len() == 4 && values[0] > 0 && values[2] > 0 {
                return Some(GuestTelemetry {
                    memory_total: values[0],
                    memory_used: values[1].min(values[0]),
                    storage_total: values[2],
                    storage_used: values[3].min(values[2]),
                });
            }
        }
    }
    None
}
fn start_vm_bounded(s: &Ssh, vm: &str) -> Result<(), String> {
    let script = format!(
        r#"set -u
log=$(mktemp /tmp/hyperbridge-vm-start.XXXXXX) || {{ echo "START_REQUEST_FAILED:cannot create temporary log" >&2; exit 70; }}
cleanup() {{ rm -f "$log"; }}
trap cleanup EXIT
timeout 90 xe vm-start uuid={} >"$log" 2>&1 &
pid=$!
deadline=$((SECONDS+90))
while [ $SECONDS -lt $deadline ]; do
  state=$(timeout 8 xe vm-param-get uuid={} param-name=power-state 2>/dev/null || echo unknown)
  if [ "$state" = "running" ]; then
    wait "$pid" 2>/dev/null || true
    exit 0
  fi
  if ! kill -0 "$pid" 2>/dev/null; then
    wait "$pid" 2>/dev/null
    result=$?
    error=$(cat "$log")
    state=$(timeout 8 xe vm-param-get uuid={} param-name=power-state 2>/dev/null || echo unknown)
    [ "$state" = "running" ] && exit 0
    echo "START_FAILED:exit=$result state=$state $error" >&2
    exit 71
  fi
  sleep 2
done
kill "$pid" >/dev/null 2>&1 || true
wait "$pid" 2>/dev/null || true
state=$(timeout 8 xe vm-param-get uuid={} param-name=power-state 2>/dev/null || echo unknown)
if [ "$state" = "running" ]; then exit 0; fi
echo "START_TIMEOUT:$state $(cat "$log")" >&2
exit 72"#,
        q(vm),
        q(vm),
        q(vm),
        q(vm)
    );
    match s.exec(&script) {
        Ok(_) => Ok(()),
        Err(error) => {
            let lower = error.to_ascii_lowercase();
            if lower.contains("start_timeout")
                || lower.contains("exit status: 72")
                || lower.contains("timed out")
            {
                Err("XCP-ng did not finish starting the VM within 90 seconds. HyperBridge cancelled the start request instead of waiting forever. The host storage backend may be locked; restart the XCP-ng host before trying again.".into())
            } else if lower.contains("start_failed") {
                Err(format!("XCP-ng rejected the VM start. {error}"))
            } else {
                Err(format!("The VM start request failed. {error}"))
            }
        }
    }
}
fn inventory(s: &Ssh) -> Result<Inventory, String> {
    // Collect all four inventory groups through one authenticated SSH process.
    // Reopening password-authenticated SSH for each group made discovery slow
    // and amplified brief sshd/XAPI stalls into apparent disconnects.
    let output = s.exec(r#"
xe template-list is-a-template=true --minimal | tr ',' '\n' | while read u; do [ -n "$u" ] && printf '%s|' "$u" && xe template-param-get uuid="$u" param-name=name-label; done
printf '\n__HB_STORAGE__\n'
xe sr-list content-type=user --minimal | tr ',' '\n' | while read u; do [ -n "$u" ] && printf '%s|' "$u" && xe sr-param-get uuid="$u" param-name=name-label; done
printf '\n__HB_NETWORKS__\n'
xe network-list --minimal | tr ',' '\n' | while read u; do [ -n "$u" ] && printf '%s|' "$u" && xe network-param-get uuid="$u" param-name=name-label; done
printf '\n__HB_VMS__\n'
xe vm-list is-control-domain=false is-a-template=false --minimal | tr ',' '\n' | while read u; do if [ -n "$u" ]; then n=$(xe vm-param-get uuid="$u" param-name=name-label); p=$(xe vm-param-get uuid="$u" param-name=power-state); a=$(xe vm-param-get uuid="$u" param-name=networks 2>/dev/null | sed -n 's/.*0\/ip: \([^;]*\).*/\1/p'); printf '%s|%s|%s|%s\n' "$u" "$n" "$p" "$a"; fi; done
"#)?;
    let (t, remaining) = output.split_once("__HB_STORAGE__").ok_or("XCP returned an incomplete template inventory.")?;
    let (r, remaining) = remaining.split_once("__HB_NETWORKS__").ok_or("XCP returned an incomplete storage inventory.")?;
    let (n, v) = remaining.split_once("__HB_VMS__").ok_or("XCP returned an incomplete network inventory.")?;
    Ok(Inventory {
        templates: parse(t),
        storage: parse(r),
        networks: parse(n),
        vms: parse_vms(v),
    })
}

fn parse_vms(s: &str) -> Vec<InventoryItem> {
    s.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '|');
            let uuid = fields.next()?.trim();
            let name = fields.next()?.trim();
            if uuid.is_empty() || name.is_empty() {
                return None;
            }
            Some(InventoryItem {
                uuid: uuid.into(),
                name: name.into(),
                power_state: fields.next().unwrap_or("").trim().into(),
                address: fields.next().unwrap_or("").trim().into(),
            })
        })
        .collect()
}
#[tauri::command]
async fn test_connection(
    connection: Connection,
    platform: String,
) -> Result<ConnectionResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let hostname = s.exec("hostname")?;
        let fingerprint = s.fingerprint()?;
        let inventory = if platform == "xcp" {
            inventory(&s)?
        } else {
            Inventory {
                templates: vec![],
                storage: vec![],
                networks: vec![],
                vms: vec![],
            }
        };
        Ok(ConnectionResponse {
            hostname,
            fingerprint,
            inventory,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn ssh_banner_at(host: &str, port: u16) -> Option<String> {
    use std::io::Read;
    use std::time::Duration;
    let address = format!("{host}:{port}").to_socket_addrs().ok()?.next()?;
    let mut stream = std::net::TcpStream::connect_timeout(&address, Duration::from_millis(240)).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(450))).ok()?;
    let mut data = [0u8; 160];
    let read = stream.read(&mut data).ok()?;
    let banner = String::from_utf8_lossy(&data[..read]).trim().to_string();
    (!banner.is_empty()).then_some(banner)
}

fn xcp_lan_candidates(connection: &Connection) -> Result<Vec<String>, String> {
    use std::net::Ipv4Addr;
    let saved: Ipv4Addr = connection.host.parse().map_err(|_| {
        "Automatic XCP recovery currently requires a saved IPv4 address.".to_string()
    })?;
    let octets = saved.octets();
    let found = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let mut workers = Vec::new();
    for start in (1u16..255).step_by(32) {
        let found = found.clone();
        let port = connection.port;
        workers.push(std::thread::spawn(move || {
            let end = (start + 32).min(255);
            for last in start..end {
                let host = format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], last);
                if let Some(banner) = ssh_banner_at(&host, port) {
                    // XCP-ng uses OpenSSH. Ignoring Dropbear endpoints prevents
                    // saved root credentials from being offered to routers/NASes.
                    if banner.to_ascii_lowercase().contains("openssh") {
                        if let Ok(mut values) = found.lock() { values.push(host); }
                    }
                }
            }
        }));
    }
    for worker in workers { let _ = worker.join(); }
    let mut values = found.lock().map_err(|_| "The XCP LAN scan did not finish cleanly.".to_string())?.clone();
    values.sort();
    values.dedup();
    if let Some(index) = values.iter().position(|host| host == &connection.host) {
        let saved = values.remove(index);
        values.insert(0, saved);
    }
    Ok(values)
}

#[tauri::command]
async fn recover_xcp_connection(connection: Connection) -> Result<RecoveredConnectionResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let original_host = connection.host.clone();
        let candidates = xcp_lan_candidates(&connection)?;
        if candidates.is_empty() {
            return Err(format!(
                "No XCP-ng SSH service was found on the {}.{}.{}.0/24 LAN. HyperBridge will retry while the server starts.",
                connection.host.split('.').next().unwrap_or("192"),
                connection.host.split('.').nth(1).unwrap_or("168"),
                connection.host.split('.').nth(2).unwrap_or("0")
            ));
        }
        let mut failures = Vec::new();
        for host in candidates {
            let mut candidate = connection.clone();
            candidate.host = host.clone();
            candidate.expected_fingerprint.clear();
            let s = match Ssh::new(candidate.clone()) {
                Ok(value) => value,
                Err(error) => { failures.push(format!("{host}: {error}")); continue; }
            };
            let identity = match s.exec("command -v xe >/dev/null 2>&1 && xe host-list --minimal >/dev/null 2>&1 && hostname") {
                Ok(value) if !value.trim().is_empty() => value,
                Ok(_) => { failures.push(format!("{host}: XCP identity was empty")); continue; }
                Err(error) => { failures.push(format!("{host}: {error}")); continue; }
            };
            let fingerprint = s.fingerprint().unwrap_or_else(|_| "verified".into());
            candidate.expected_fingerprint = fingerprint.clone();
            let inventory = inventory(&s)?;
            return Ok(RecoveredConnectionResponse {
                address_changed: host != original_host,
                connection: candidate,
                response: ConnectionResponse { hostname: identity.trim().into(), fingerprint, inventory },
            });
        }
        let detail = failures.into_iter().take(3).collect::<Vec<_>>().join("; ");
        Err(format!("SSH devices were found, but none authenticated as the saved XCP-ng host. {detail}"))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_vms(connection: Connection) -> Result<Vec<InventoryItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        Ok(inventory(&s)?.vms)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_running_vms(connection: Connection) -> Result<Vec<InventoryItem>, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 s.ensure_xapi()?;
 let command="xe vm-list power-state=running is-control-domain=false is-a-template=false --minimal";
 let uuid_output=match s.exec(command){
  Ok(output)=>output,
  Err(first)=>{
   // This is a read-only request. A single fresh SSH retry handles the short
   // socket race seen immediately after XCP/XAPI becomes reachable again.
   std::thread::sleep(std::time::Duration::from_millis(500));
   s.exec(command).map_err(|second|format!("Could not read XCP's running VM inventory after two attempts. First attempt: {first}. Second attempt: {second}"))?
  }
 };
 let mut running=Vec::new();
 for uuid in ids(&uuid_output){
  let name=s.exec(&format!("xe vm-param-get uuid={} param-name=name-label",q(uuid)))?;
  running.push(InventoryItem{uuid:uuid.to_string(),name,power_state:"running".into(),address:String::new()});
 }
 Ok(running)
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn save_server_activity_log(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !path.to_ascii_lowercase().ends_with(".csv") {
            return Err("Choose a .csv filename for the activity record.".into());
        }
        fs::write(path, content).map_err(|e| format!("Could not save the activity record: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn finalize_vm_install(connection: Connection, vm_uuid: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 s.ensure_xapi()?;
 let disks=s.exec(&format!("xe vbd-list vm-uuid={} type=Disk params=vdi-uuid --minimal",q(&vm_uuid)))?;
 let disk_ids=ids(&disks);
 if disk_ids.is_empty(){return Err("This VM has no system disk. Installation cannot be completed.".into())}
 // XCP-ng commonly exposes an attached VDI here as its VHD storage object,
 // not as a guest-visible block device. Inspecting that object with fdisk can
 // falsely report that an installed Windows disk has no partition table. The
 // user explicitly confirms the desktop is installed; verify the system-disk
 // attachment, installer-media ejection, and disk-first boot configuration.
 for disk in &disk_ids{
  let size=s.exec(&format!("xe vdi-param-get uuid={} param-name=virtual-size",q(disk)))?;
  if size.trim().parse::<u64>().unwrap_or(0)==0{return Err("The VM system disk has no usable capacity. Setup remains incomplete.".into())}
 }
 let cds=s.exec(&format!("xe vbd-list vm-uuid={} type=CD --minimal",q(&vm_uuid)))?;
 let mut media_ejected=true;
 for cd in ids(&cds){
  let empty=s.exec(&format!("xe vbd-param-get uuid={} param-name=empty",q(cd)))?;
  if empty.trim()!="true"&&s.exec_retry(&format!("xe vbd-eject uuid={}",q(cd))).is_err(){media_ejected=false;}
  if s.exec(&format!("xe vbd-param-get uuid={} param-name=empty",q(cd)))?.trim()!="true"{media_ejected=false;}
  s.exec(&format!("xe vbd-param-set uuid={} bootable=false",q(cd)))?;
 }
 s.exec(&format!("xe vm-param-set uuid={} HVM-boot-policy='BIOS order' HVM-boot-params:order=c",q(&vm_uuid)))?;
 if s.exec(&format!("xe vm-param-get uuid={} param-name=HVM-boot-params param-key=order",q(&vm_uuid)))?.trim()!="c"{return Err("Disk boot configuration could not be verified. Setup remains incomplete.".into())}
 Ok(if media_ejected{"OS installation confirmed. Installer media was ejected and disk-first boot was verified.".into()}else{"OS installation confirmed and disk-only boot was verified. XCP kept the installer ISO mounted while the VM was active, but it is no longer bootable.".into()})
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn delete_vm(
    connection: Connection,
    vm_uuid: String,
    vm_name: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        if vm_uuid.len() != 36 || !vm_uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return Err("The selected VM has an invalid identifier.".into());
        }
        let found = s.exec(&format!(
            "xe vm-list uuid={} is-control-domain=false is-a-template=false --minimal",
            q(&vm_uuid)
        ))?;
        if !ids(&found).iter().any(|id| *id == vm_uuid) {
            return Err(format!(
                "VM '{}' was not found on this XCP-ng server.",
                vm_name
            ));
        }
        let actual = s.exec(&format!(
            "xe vm-param-get uuid={} param-name=name-label",
            q(&vm_uuid)
        ))?;
        if actual.trim() != vm_name.trim() {
            return Err(
                "The VM name changed after it was selected. Refresh the list and try again.".into(),
            );
        }
        let state = s.exec(&format!(
            "xe vm-param-get uuid={} param-name=power-state",
            q(&vm_uuid)
        ))?;
        if !state.eq_ignore_ascii_case("halted") {
            s.exec(&format!("xe vm-shutdown uuid={} force=true", q(&vm_uuid)))?;
        }
        s.exec(&format!("xe vm-uninstall uuid={} force=true", q(&vm_uuid)))?;
        Ok(format!("Deleted VM '{}' and its virtual disks.", vm_name))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn configure_gpu_passthrough(
    connection: Connection,
    vm_name: String,
) -> Result<GpuPassthroughResponse, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 // Xen owns the IOMMU on XCP-ng, so Linux's /sys/kernel/iommu_groups can be
 // empty even when VT-d/AMD-Vi is working. Prefer Xen's boot diagnostics and
 // only block on an explicit disabled/failed report; an inconclusive probe is
 // allowed to continue to the authoritative PCI reservation checks below.
 let iommu=s.exec("log=$(xl dmesg 2>/dev/null || true); if printf '%s' \"$log\" | grep -Eiq 'I/O virtualisation enabled|I/O virtualization enabled|Intel VT-d.*enabled|AMD-Vi.*enabled|IOMMU.*enabled'; then echo active; elif printf '%s' \"$log\" | grep -Eiq 'IOMMU.*(disabled|failed)|VT-d.*disabled|AMD-Vi.*disabled'; then echo disabled; else echo unknown; fi")?;
 if iommu.trim()=="disabled"{return Err("Xen reports that IOMMU is disabled or failed during boot. Verify Intel VT-d or AMD-Vi/IOMMU in BIOS, save the setting, and reboot the physical server.".into())}
 let iommu_note=if iommu.trim()=="active"{"Xen reports IOMMU active"}else{"Xen IOMMU status was inconclusive, so PCI reservation was checked directly"};
 let found=s.exec(&format!("xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",q(&vm_name)))?;
 let vm=found.split(',').find(|v|!v.trim().is_empty()).map(str::trim).ok_or_else(||format!("VM '{}' was not found.",vm_name))?;
 let state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(vm)))?;
 if !state.eq_ignore_ascii_case("halted"){return Err(format!("Shut down {} before configuring GPU passthrough. Its current state is {}.",vm_name,state))}
 let listed=s.exec("lspci -Dnn | awk 'tolower($0) ~ /nvidia/ {print $1}'")?;
 let devices:Vec<&str>=listed.lines().map(str::trim).filter(|id|!id.is_empty()&&id.chars().all(|c|c.is_ascii_hexdigit()||c==':'||c=='.')).collect();
 if devices.is_empty(){return Err("No NVIDIA PCI functions were detected on the XCP-ng host.".into())}
 let assignable=s.exec("xl pci-assignable-list 2>/dev/null || true")?;
 let currently_assignable:Vec<&str>=assignable.lines().map(str::trim).filter(|id|!id.is_empty()).collect();
 let missing:Vec<&str>=devices.iter().copied().filter(|id|!currently_assignable.contains(id)).collect();
 if !missing.is_empty(){
  let mut prepared:Vec<String>=Vec::new();
  for id in &missing{
   let pci=s.exec(&format!("xe pci-list pci-id={} --minimal",q(id)))?;
   let pci_uuid=pci.split(',').find(|v|!v.trim().is_empty()).map(str::trim).ok_or_else(||format!("XCP-ng did not return a PCI UUID for {id}. Update XCP-ng 8.3 and rescan PCI devices."))?;
   s.exec(&format!("xe pci-disable-dom0-access uuid={}",q(pci_uuid))).map_err(|error|format!("Host preflight passed, but XCP-ng could not reserve NVIDIA function {id} from dom0. {error}"))?;
   prepared.push((*id).to_string());
  }
  return Ok(GpuPassthroughResponse{message:format!("Host preflight passed: {iommu_note}, and NVIDIA functions {} were reserved from dom0. Restart the XCP-ng host, then run GPU Passthrough Setup again to assign them to {}.",prepared.join(", "),vm_name),assigned:false,reboot_required:true})
 }
 let assignment=devices.iter().map(|id|format!("0/{id}")).collect::<Vec<_>>().join(",");
 s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}",q(vm),q(&assignment))).map_err(|error|format!("Host preflight passed, but the NVIDIA devices were not assigned to {vm_name}. {error}"))?;
 Ok(GpuPassthroughResponse{message:format!("Host preflight passed: {iommu_note}, and {} is assignable. Assigned all NVIDIA functions ({}) to {}.",devices[0],devices.join(", "),vm_name),assigned:true,reboot_required:false})
 }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn gpu_passthrough_status(connection: Connection, vm_name: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let found = s.exec(&format!(
            "xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",
            q(&vm_name)
        ))?;
        let vm = found
            .split(',')
            .find(|v| !v.trim().is_empty())
            .map(str::trim)
            .ok_or_else(|| format!("VM '{}' was not found.", vm_name))?;
        let assigned = s.exec(&format!(
            "xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true",
            q(vm)
        ))?;
        Ok(!assigned.trim().is_empty())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn switch_gpu_passthrough(
    connection: Connection,
    target_vm_uuid: String,
    target_vm_name: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 if target_vm_uuid.len()!=36||!target_vm_uuid.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Err("The selected destination VM has an invalid identifier.".into())}
 let found=s.exec(&format!("xe vm-list uuid={} is-control-domain=false is-a-template=false --minimal",q(&target_vm_uuid)))?;
 if !ids(&found).iter().any(|id|*id==target_vm_uuid){return Err(format!("Destination VM '{}' was not found on this XCP-ng server.",target_vm_name))}
 let actual=s.exec(&format!("xe vm-param-get uuid={} param-name=name-label",q(&target_vm_uuid)))?;
 if actual.trim()!=target_vm_name.trim(){return Err("The destination VM name changed after selection. Refresh the list and try again.".into())}
 let target_state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&target_vm_uuid)))?;
 if !target_state.eq_ignore_ascii_case("halted"){return Err(format!("Shut down {} before switching GPU passthrough. Its current state is {}.",target_vm_name,target_state))}

 let listed=s.exec("lspci -Dnn | awk 'tolower($0) ~ /nvidia/ {print $1}'")?;
 let devices:Vec<String>=listed.lines().map(str::trim).filter(|id|!id.is_empty()&&id.chars().all(|c|c.is_ascii_hexdigit()||c==':'||c=='.')).map(str::to_string).collect();
 if devices.is_empty(){return Err("No NVIDIA PCI functions were detected on the XCP-ng host.".into())}
 let assignable=s.exec("xl pci-assignable-list 2>/dev/null || true")?;
 let assignable_ids:Vec<&str>=assignable.lines().map(str::trim).filter(|id|!id.is_empty()).collect();
 let unavailable:Vec<&String>=devices.iter().filter(|id|!assignable_ids.iter().any(|candidate|candidate==&id.as_str())).collect();
 if !unavailable.is_empty(){return Err(format!("The NVIDIA PCI functions {} are not reserved for passthrough. Run GPU Passthrough Setup first and restart the XCP-ng host if requested.",unavailable.iter().map(|id|id.as_str()).collect::<Vec<_>>().join(", ")))}

 let vm_list=s.exec("xe vm-list is-control-domain=false is-a-template=false --minimal")?;
 let vm_ids=ids(&vm_list);
 let is_gpu_entry=|entry:&str|devices.iter().any(|id|entry.trim().ends_with(id));
 let mut sources:Vec<(String,String,Vec<String>)>=Vec::new();
 let mut current_names:Vec<String>=Vec::new();
 for vm_uuid in vm_ids{
  let pci=s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true",q(&vm_uuid)))?;
  let entries:Vec<String>=pci.split(',').map(str::trim).filter(|entry|!entry.is_empty()).map(str::to_string).collect();
  if !entries.iter().any(|entry|is_gpu_entry(entry)){continue}
  let name=s.exec(&format!("xe vm-param-get uuid={} param-name=name-label",q(&vm_uuid)))?;
  current_names.push(name.trim().to_string());
  if vm_uuid==target_vm_uuid{continue}
  let state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))?;
  if !state.eq_ignore_ascii_case("halted"){return Err(format!("Shut down the current GPU VM '{}' before switching. Its current state is {}.",name.trim(),state))}
  sources.push((vm_uuid.to_string(),name.trim().to_string(),entries));
 }

 for (vm_uuid,_,entries) in &sources{
  let kept:Vec<&str>=entries.iter().map(String::as_str).filter(|entry|!is_gpu_entry(entry)).collect();
  if kept.is_empty(){s.exec(&format!("xe vm-param-remove uuid={} param-name=other-config param-key=pci 2>/dev/null || true",q(vm_uuid)))?;}
  else{s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}",q(vm_uuid),q(&kept.join(","))))?;}
 }

 let existing=s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true",q(&target_vm_uuid)))?;
 let mut target_entries:Vec<String>=existing.split(',').map(str::trim).filter(|entry|!entry.is_empty()&&!is_gpu_entry(entry)).map(str::to_string).collect();
 target_entries.extend(devices.iter().map(|id|format!("0/{id}")));
 s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}",q(&target_vm_uuid),q(&target_entries.join(",")))).map_err(|error|format!("The GPU was detached from its previous VM, but could not be assigned to {}. {}",target_vm_name,error))?;
 let previous=if current_names.is_empty(){"no VM".into()}else{current_names.join(", ")};
 Ok(format!("Moved all NVIDIA PCI functions ({}) from {} to {}. Unrelated PCI passthrough devices were preserved. Start {} and verify the NVIDIA driver with nvidia-smi.",devices.join(", "),previous,target_vm_name,target_vm_name))
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn undo_gpu_passthrough(connection: Connection, vm_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 let found=s.exec(&format!("xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",q(&vm_name)))?;
 let vm=found.split(',').find(|v|!v.trim().is_empty()).map(str::trim);
 if let Some(vm)=vm{
  let state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(vm)))?;
  if !state.eq_ignore_ascii_case("halted"){return Err(format!("Shut down {} before undoing GPU passthrough. Its current state is {}.",vm_name,state))}
  s.exec(&format!("xe vm-param-remove uuid={} param-name=other-config param-key=pci 2>/dev/null || true",q(vm)))?;
 }
 let listed=s.exec("lspci -Dnn | awk 'tolower($0) ~ /nvidia/ {print $1}'")?;
 let mut restored:Vec<String>=Vec::new();
 for id in listed.lines().map(str::trim).filter(|id|!id.is_empty()&&id.chars().all(|c|c.is_ascii_hexdigit()||c==':'||c=='.')){
  let pci=s.exec(&format!("xe pci-list pci-id={} --minimal",q(id)))?;
  for pci_uuid in pci.split(',').map(str::trim).filter(|v|!v.is_empty()){s.exec(&format!("xe pci-enable-dom0-access uuid={}",q(pci_uuid)))?;}
  restored.push(id.to_string());
 }
 Ok(format!("{} Restored dom0 access to {}. Reboot the XCP-ng host to complete the change.",if vm.is_some(){format!("Removed the GPU assignment from {}.",vm_name)}else{format!("The deleted VM '{}' no longer needed to be detached.",vm_name)},if restored.is_empty(){"the NVIDIA GPU".into()}else{restored.join(", ")}))
 }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn dashboard_stats(
    connection: Connection,
    vm_uuid: String,
    vm_name: String,
    vm_address: String,
    guest_username: String,
    all_vms: bool,
) -> Result<DashboardStats, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 if all_vms{
  let pool_ids=s.exec("xe pool-list --minimal")?;let host_ids=s.exec("xe host-list --minimal")?;let vm_ids=s.exec("xe vm-list is-control-domain=false is-a-template=false --minimal")?;
  let mut ram_total=0;let mut ram_free=0;
  let metric_ids=s.exec("xe host-list params=metrics --minimal")?;
  for metric in ids(&metric_ids){ram_total+=number(&s.exec(&format!("xe host-metrics-param-get uuid={} param-name=memory-total",q(metric))).unwrap_or_default());ram_free+=number(&s.exec(&format!("xe host-metrics-param-get uuid={} param-name=memory-free",q(metric))).unwrap_or_default());}
  if ram_total==0{ram_total=number(&s.exec("xl info | awk '/^total_memory/ {printf \"%.0f\", $3*1048576}'").unwrap_or_default());ram_free=number(&s.exec("xl info | awk '/^free_memory/ {printf \"%.0f\", $3*1048576}'").unwrap_or_default());}
  let cpu_values=s.exec("xe host-cpu-list params=utilisation --minimal")?;let cpu_count=ids(&s.exec("xe host-cpu-list --minimal")?).len() as u64;
  let mut storage_total=0;let mut storage_used=0;let sr_ids=s.exec("xe sr-list content-type=user --minimal")?;
  for sr in ids(&sr_ids){storage_total+=number(&s.exec(&format!("xe sr-param-get uuid={} param-name=physical-size",q(sr)))?);storage_used+=number(&s.exec(&format!("xe sr-param-get uuid={} param-name=physical-utilisation",q(sr)))?);}
  let running_vms=s.exec("xe vm-list is-control-domain=false is-a-template=false power-state=running --minimal").ok().map(|v|ids(&v).len() as u64);
  let alarms=dashboard_alarm_count(&s,None);
  let tasks=s.exec("xe task-list status=pending --minimal").ok().map(|v|ids(&v).len() as u64);
  Ok(DashboardStats{pools:ids(&pool_ids).len() as u64,hosts:ids(&host_ids).len() as u64,vms:ids(&vm_ids).len() as u64,ram_used:Some(ram_total.saturating_sub(ram_free)),ram_total,cpu_percent:average_percent(&cpu_values),cpu_count,storage_used,storage_total,storage_activity:None,guest_telemetry:false,running_vms,alarms,tasks})
 }else{
  let valid=vm_uuid.len()==36&&vm_uuid.chars().all(|c|c.is_ascii_hexdigit()||c=='-');let uuid=if valid{vm_uuid}else{let found=s.exec(&format!("xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",q(&vm_name)))?;ids(&found).first().map(|v|v.to_string()).ok_or_else(||format!("VM '{}' was not found.",vm_name))?};
  // Current XCP-ng releases expose live guest telemetry through VM data sources.
  // Older VM.metrics commands are not available on every host and must not make
  // configured RAM, vCPU, and storage information disappear from the dashboard.
  let mut ram_total=number(&s.exec(&format!("xe vm-param-get uuid={} param-name=memory-static-max",q(&uuid)))?);
  // XCP's VM memory source is allocated/ballooned capacity, not in-guest use.
  // Do not present it as utilization when the guest publishes no used/free RAM.
  let mut ram_used=None;
  let cpu_count=number(&s.exec(&format!("xe vm-param-get uuid={} param-name=VCPUs-at-startup",q(&uuid)))?);
  let cpu_values=s.exec(&format!("xe vm-param-get uuid={} param-name=VCPUs-utilisation",q(&uuid))).unwrap_or_default();
  let mut storage_total=0;let mut storage_used=0;let disk_ids=s.exec(&format!("xe vbd-list vm-uuid={} type=Disk params=vdi-uuid --minimal",q(&uuid)))?;
  for disk in ids(&disk_ids){storage_total+=number(&s.exec(&format!("xe vdi-param-get uuid={} param-name=virtual-size",q(disk)))?);storage_used+=number(&s.exec(&format!("xe vdi-param-get uuid={} param-name=physical-utilisation",q(disk)))?);}
  let storage_activity=s.exec(&format!("xe vm-data-source-query uuid={} data-source=vbd_xvda_io_throughput_total",q(&uuid))).ok().and_then(|value|value.trim().parse::<f64>().ok()).filter(|value|value.is_finite()&&*value>=0.0);
  let address=if vm_address.trim().is_empty(){s.exec(&format!("xe vm-param-get uuid={} param-name=networks",q(&uuid))).ok().and_then(|value|vm_ipv4(&value)).unwrap_or_default()}else{vm_address.trim().to_string()};
  let guest=collect_guest_telemetry(&vm_name,&address,&guest_username);
  let guest_telemetry=guest.is_some();
  if let Some(guest)=guest{ram_total=guest.memory_total;ram_used=Some(guest.memory_used);storage_total=guest.storage_total;storage_used=guest.storage_used;}
  let running_vms=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&uuid))).ok().map(|v|if v.eq_ignore_ascii_case("running"){1}else{0});
  let alarms=dashboard_alarm_count(&s,Some(&uuid));
  let tasks=s.exec(&format!("xe vm-param-get uuid={} param-name=current-operations",q(&uuid))).ok().map(|v|v.split(';').filter(|v|v.contains(':')).count() as u64);
  Ok(DashboardStats{pools:0,hosts:0,vms:1,ram_used,ram_total,cpu_percent:average_percent(&cpu_values),cpu_count,storage_used,storage_total,storage_activity,guest_telemetry,running_vms,alarms,tasks})
 }
}).await.map_err(|e|e.to_string())?
}

fn dashboard_alarm_count(s: &Ssh, vm: Option<&str>) -> Option<u64> {
    let filter = vm
        .map(|id| format!(" obj-uuid={}", q(id)))
        .unwrap_or_default();
    s.exec(&format!(
        "xe message-list{filter} params=priority --minimal"
    ))
    .ok()
    .map(|values| {
        values
            .split(',')
            .filter_map(|v| v.trim().parse::<u64>().ok())
            .filter(|p| *p <= 3)
            .count() as u64
    })
}

#[tauri::command]
async fn create_guest_user(config: GuestUserConfig) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 if config.vm_uuid.trim().is_empty(){return Err("Select the VM that should receive this user.".into())}
 if config.guest_host.trim().is_empty(){return Err("Enter the VM's IP address or hostname.".into())}
 if config.username.is_empty()||!config.username.chars().all(|c|c.is_ascii_alphanumeric()||c=='_'||c=='-'||c=='.'){return Err("Username may contain letters, numbers, periods, underscores, and hyphens.".into())}
 if config.password.is_empty(){return Err("Enter a password for the new user.".into())}
 let guest=Connection{host:config.guest_host,port:config.guest_port,username:config.admin_username,password:config.admin_password,expected_fingerprint:String::new()};let ssh=Ssh::new(guest)?;
 if config.os=="windows"{
  let ps_quote=|v:&str|v.replace('\'',"''");let user=ps_quote(&config.username);let pass=ps_quote(&config.password);
  let mut script=format!("$ErrorActionPreference='Stop';$p=ConvertTo-SecureString '{}' -AsPlainText -Force;if(Get-LocalUser -Name '{}' -ErrorAction SilentlyContinue){{Set-LocalUser -Name '{}' -Password $p}}else{{New-LocalUser -Name '{}' -Password $p -PasswordNeverExpires}}",pass,user,user,user);
  if config.administrator{script.push_str(&format!(";Add-LocalGroupMember -Group 'Administrators' -Member '{}' -ErrorAction SilentlyContinue",user));}
  let utf16:Vec<u8>=script.encode_utf16().flat_map(|unit|unit.to_le_bytes()).collect();ssh.exec(&format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}",b64(&utf16))).map_err(|e|format!("Could not create the Windows user. Windows OpenSSH Server must be running in the VM. {e}"))?;
 }else if config.os=="linux"{
  let user=q(&config.username);let pair=q(&format!("{}:{}",config.username,config.password));let mut cmd=format!("id -u {user} >/dev/null 2>&1 || useradd -m -s /bin/bash {user}; printf %s {pair} | chpasswd");
  if config.administrator{cmd.push_str(&format!("; if getent group sudo >/dev/null; then usermod -aG sudo {user}; elif getent group wheel >/dev/null; then usermod -aG wheel {user}; else echo 'No sudo or wheel group exists' >&2; exit 1; fi"));}ssh.exec(&cmd).map_err(|e|format!("Could not create the Linux user. Connect with root or another account allowed to manage users. {e}"))?;
 }else{return Err("Unsupported guest operating system.".into())}
 Ok(format!("{} is now configured on {}.",config.username,config.vm_name))
 }).await.map_err(|e|e.to_string())?
}

fn credential_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    let dir = PathBuf::from(base).join("XCP Core");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("connection.dat"))
}
#[tauri::command]
async fn save_connection(connection: Connection) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move||{
 let path=credential_path()?;let json=serde_json::to_string(&connection).map_err(|e|e.to_string())?;
 let script="Add-Type -AssemblyName System.Security;$plain=[Console]::In.ReadToEnd();$bytes=[Text.Encoding]::UTF8.GetBytes($plain);$encrypted=[Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);[IO.File]::WriteAllBytes($env:XCP_CORE_CREDENTIAL_PATH,$encrypted)";
 let mut command=Command::new("powershell.exe");command.args(["-NoProfile","-NonInteractive","-Command",script]).env("XCP_CORE_CREDENTIAL_PATH",path.to_str().ok_or("Invalid credential path")?).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());#[cfg(windows)]command.creation_flags(0x08000000);let mut child=command.spawn().map_err(|e|e.to_string())?;
 use std::io::Write;if let Some(mut input)=child.stdin.take(){input.write_all(json.as_bytes()).map_err(|e|e.to_string())?;}let output=child.wait_with_output().map_err(|e|e.to_string())?;if !output.status.success(){return Err(String::from_utf8_lossy(&output.stderr).trim().into())}Ok(())
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
async fn load_connection() -> Result<Option<Connection>, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let path=credential_path()?;if !path.exists(){return Ok(None)}let script="Add-Type -AssemblyName System.Security;$encrypted=[IO.File]::ReadAllBytes($env:XCP_CORE_CREDENTIAL_PATH);$bytes=[Security.Cryptography.ProtectedData]::Unprotect($encrypted,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);[Console]::Out.Write([Text.Encoding]::UTF8.GetString($bytes))";
 let mut command=Command::new("powershell.exe");command.args(["-NoProfile","-NonInteractive","-Command",script]).env("XCP_CORE_CREDENTIAL_PATH",path.to_str().ok_or("Invalid credential path")?).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());#[cfg(windows)]command.creation_flags(0x08000000);let output=command.output().map_err(|e|e.to_string())?;if !output.status.success(){return Err(String::from_utf8_lossy(&output.stderr).trim().into())}let saved=serde_json::from_slice(&output.stdout).map_err(|e|e.to_string())?;Ok(Some(saved))
 }).await.map_err(|e|e.to_string())?
}

fn omnirig_credential_path(vm_uuid: &str) -> Result<PathBuf, String> {
    if vm_uuid.len() != 36 || !vm_uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("The VM identifier is invalid.".into());
    }
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    let dir = PathBuf::from(base).join("HyperBridge").join("OmniRig").join("Credentials");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{vm_uuid}.dat")))
}

#[tauri::command]
async fn save_omnirig_guest(vm_uuid: String, guest: OmniRigGuest) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = omnirig_credential_path(&vm_uuid)?;
        let json = serde_json::to_string(&guest).map_err(|e| e.to_string())?;
        let script = "Add-Type -AssemblyName System.Security;$plain=[Console]::In.ReadToEnd();$bytes=[Text.Encoding]::UTF8.GetBytes($plain);$encrypted=[Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);[IO.File]::WriteAllBytes($env:HYPERBRIDGE_OMNIRIG_CREDENTIAL_PATH,$encrypted)";
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("HYPERBRIDGE_OMNIRIG_CREDENTIAL_PATH", path.to_str().ok_or("Invalid credential path")?).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(windows)] command.creation_flags(0x08000000);
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        use std::io::Write;
        if let Some(mut input) = child.stdin.take() { input.write_all(json.as_bytes()).map_err(|e| e.to_string())?; }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).trim().into()); }
        Ok(())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_omnirig_guest(vm_uuid: String) -> Result<Option<OmniRigGuest>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = omnirig_credential_path(&vm_uuid)?;
        if !path.exists() { return Ok(None); }
        let script = "Add-Type -AssemblyName System.Security;$encrypted=[IO.File]::ReadAllBytes($env:HYPERBRIDGE_OMNIRIG_CREDENTIAL_PATH);$bytes=[Security.Cryptography.ProtectedData]::Unprotect($encrypted,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser);[Console]::Out.Write([Text.Encoding]::UTF8.GetString($bytes))";
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("HYPERBRIDGE_OMNIRIG_CREDENTIAL_PATH", path.to_str().ok_or("Invalid credential path")?).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)] command.creation_flags(0x08000000);
        let output = command.output().map_err(|e| e.to_string())?;
        if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).trim().into()); }
        serde_json::from_slice(&output.stdout).map(Some).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn vm_power(
    connection: Connection,
    vm_uuid: String,
    action: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;let current=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))?;
 match action.as_str(){
  "status"=>{},
  "start"=>{
   if current.eq_ignore_ascii_case("halted"){
    s.ensure_virtual_disk_service()?;
    start_vm_bounded(&s,&vm_uuid)?;
   }
  },
  "reboot"=>{s.exec(&format!("xe vm-reboot uuid={}",q(&vm_uuid)))?;},
  "shutdown"=>{if current.eq_ignore_ascii_case("running"){s.exec(&format!("xe vm-shutdown uuid={}",q(&vm_uuid)))?;}},
  _=>return Err("Unsupported VM power action".into())
 }
 s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn vm_keep_off(
    connection: Connection,
    vm_uuid: String,
    force: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 s.ensure_xapi()?;
 let state=s.exec_retry(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))?;
 s.exec_retry(&format!("xe vm-param-set uuid={} other-config:auto_poweron=false",q(&vm_uuid)))?;
 let marker="/var/opt/xcp-core/restart-vms";s.exec_retry(&format!("if [ -f {marker} ]; then grep -vxF {} {marker} > {marker}.tmp || true; mv {marker}.tmp {marker}; fi",q(&vm_uuid)))?;
 if state.eq_ignore_ascii_case("running"){let _=s.exec_retry(&format!("timeout 12 xe vm-shutdown uuid={} >/dev/null 2>&1 || true",q(&vm_uuid)));}
 let mut final_state=String::new();for _ in 0..3{final_state=s.exec_retry(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid))).unwrap_or_else(|_|"unknown".into());if final_state.eq_ignore_ascii_case("halted"){break}std::thread::sleep(std::time::Duration::from_secs(2));}
 if !final_state.eq_ignore_ascii_case("halted")&&!force{return Err(format!("VM_STILL_RUNNING:{}",final_state))}
 if !final_state.eq_ignore_ascii_case("halted")&&force{s.exec_retry(&format!("timeout 20 xe vm-shutdown uuid={} force=true >/dev/null 2>&1 || true",q(&vm_uuid)))?;final_state=s.exec_retry(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))?;}
 if !final_state.eq_ignore_ascii_case("halted"){return Err(format!("The VM is still {final_state} after the shutdown request."))}
 Ok("VM is shut down, automatic power-on is disabled, and it was removed from the pending restart list.".into())
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn host_status(connection: Connection) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Availability monitoring must not compete with normal dashboard SSH
        // work or treat a briefly busy XAPI service as a dead hypervisor. A
        // successful connection to the configured SSH socket is sufficient;
        // authenticated XCP checks still run for every real operation.
        let endpoint = format!("{}:{}", connection.host.trim(), connection.port);
        let addresses = endpoint
            .to_socket_addrs()
            .map_err(|error| format!("Could not resolve the hypervisor address: {error}"))?;
        let mut last_error = None;
        for address in addresses {
            match std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(1500)) {
                Ok(stream) => {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    return Ok(connection.host);
                }
                Err(error) => last_error = Some(error),
            }
        }
        Err(format!("The hypervisor SSH port is unreachable: {}", last_error.map(|error| error.to_string()).unwrap_or_else(|| "no address was available".into())))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn host_power(
    connection: Connection,
    platform: String,
    action: String,
    force_vms: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 if action!="shutdown"&&action!="reboot"{return Err("Unsupported server power action".into())}
 if platform=="xcp"{
  s.ensure_xapi()?;
  let shutdown_script=format!(r#"running=$(xe vm-list power-state=running is-control-domain=false is-a-template=false --minimal | tr ',' ' ')
if [ '{}' = 'reboot' ]; then mkdir -p /var/opt/xcp-core; saved=$([ -f /var/opt/xcp-core/restart-vms ] && cat /var/opt/xcp-core/restart-vms || true); printf '%s\n%s\n' "$saved" "$running" | tr ' ' '\n' | sed '/^$/d' | sort -u > /var/opt/xcp-core/restart-vms; fi
for vm in $running; do timeout 20 xe vm-shutdown uuid="$vm" >/dev/null 2>&1 || true; done
i=0; remaining="$running"; while [ -n "$remaining" ] && [ $i -lt 6 ]; do next=''; for vm in $remaining; do state=$(xe vm-param-get uuid="$vm" param-name=power-state 2>/dev/null || echo unknown); [ "$state" = running ] && next="$next $vm"; done; remaining="$next"; [ -n "$remaining" ] && sleep 5; i=$((i+1)); done
if [ -n "$remaining" ] && [ '{}' != 'true' ]; then printf '__HB_REMAINING__'; for vm in $remaining; do xe vm-param-get uuid="$vm" param-name=name-label 2>/dev/null || printf '%s' "$vm"; printf '|'; done; exit 0; fi
if [ '{}' = 'true' ]; then for vm in $remaining; do timeout 15 xe vm-shutdown uuid="$vm" force=true >/dev/null 2>&1 || true; done; fi
printf '__HB_SHUTDOWN_READY__'"#,action,force_vms,force_vms);
  let shutdown_result=s.exec_retry(&shutdown_script)?;
  if let Some(names)=shutdown_result.split_once("__HB_REMAINING__").map(|(_,value)|value.trim_matches('|')){return Err(format!("VMS_STILL_RUNNING:{}",names.replace('|'," | ")))}
  if !shutdown_result.contains("__HB_SHUTDOWN_READY__"){return Err("XCP did not confirm that its virtual machines are ready for host shutdown.".into())}
   let operation=if action=="shutdown"{"xe host-shutdown host=\"$(hostname)\""}else{"xe host-reboot host=\"$(hostname)\""};
   s.exec_allow_disconnect_retry(&format!("nohup sh -c 'sleep 2; sync; {}' >/tmp/hyperbridge-host-power.log 2>&1 </dev/null &",operation))?;
 }else{
  let operation=if action=="shutdown"{"shutdown -h now"}else{"reboot"};
  s.exec_allow_disconnect(operation)?;
 }
 Ok(if action=="shutdown"{"Power off command sent successfully. The server connection is closing now.".into()}else{String::new()})
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn resume_host_vms(connection: Connection) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;
 let mut ready=false;for _ in 0..24{if s.exec("timeout 8 xe host-list --minimal").map(|v|!v.trim().is_empty()).unwrap_or(false){ready=true;break}std::thread::sleep(std::time::Duration::from_secs(5));}
 if !ready{return Err("XCP-ng restarted, but XAPI did not become ready within two minutes. VM restoration remains pending.".into())}
 let marker="/var/opt/xcp-core/restart-vms";let saved=s.exec(&format!("[ -f {marker} ] && cat {marker} || true"))?;
 let mut started=Vec::new();for vm in saved.lines().map(str::trim).filter(|v|!v.is_empty()){if s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(vm))).unwrap_or_default().eq_ignore_ascii_case("halted"){start_vm_bounded(&s,vm)?;started.push(s.exec(&format!("xe vm-param-get uuid={} param-name=name-label",q(vm))).unwrap_or_else(|_|vm.into()));}}
 if !saved.trim().is_empty(){s.exec(&format!("rm -f {marker}"))?;}Ok(if started.is_empty(){"No previously running VMs needed to be started.".into()}else{format!("Started previously running VMs: {}",started.join(", "))})
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn clear_host_restart_plan(connection: Connection) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        s.exec("rm -f /var/opt/xcp-core/restart-vms")?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn parse_usb_inventory(output: &str) -> Result<Vec<UsbDevice>, String> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let p: Vec<&str> = line.split('\t').collect();
            if p.len() != 13 || p[12] != "END" {
                return Err(
                    "Incomplete USB inventory received from XCP-ng; refresh before assigning."
                        .into(),
                );
            }
            let speed = p[10]
                .parse::<f64>()
                .map_err(|_| "XCP-ng returned an invalid USB speed.")?;
            Ok(UsbDevice {
                pusb_uuid: p[0].into(),
                description: p[1].into(),
                vendor: p[2].into(),
                product: p[3].into(),
                serial: p[4].into(),
                enabled: p[5] == "true",
                attached: p[6] == "true",
                assigned_vm: p[7].into(),
                assigned_vm_uuid: p[8].into(),
                path: p[9].into(),
                speed_mbps: speed,
                controller: p[11].into(),
                direct_supported: speed <= 480.0,
            })
        })
        .collect()
}

#[tauri::command]
async fn list_usb_devices(
    connection: Connection,
    vm_uuid: String,
) -> Result<Vec<UsbDevice>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let command = format!(
            "bash -c {} -- {}",
            q(include_str!("../../resources/usb_inventory.sh")),
            q(&vm_uuid)
        );
        parse_usb_inventory(&s.exec(&command)?)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_live_usb_devices(connection: Connection) -> Result<Vec<LiveUsbDevice>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let output = s
            .exec(&format!(
                "timeout 8 bash -c {}",
                q(include_str!("../../resources/live_usb_inventory.sh"))
            ))
            .map_err(|error| {
                format!("Live USB scan did not finish within eight seconds. {error}")
            })?;
        output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                if fields.len() != 8 || fields[7] != "END" {
                    return Err("Incomplete live USB inventory received from XCP-ng.".into());
                }
                Ok(LiveUsbDevice {
                    identity: fields[0].into(),
                    vendor: fields[1].into(),
                    product: fields[2].into(),
                    serial: fields[3].into(),
                    path: fields[4].into(),
                    speed_mbps: fields[5]
                        .parse()
                        .map_err(|_| "XCP-ng returned an invalid live USB speed.")?,
                    controller: fields[6].into(),
                })
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_usb_controllers(connection: Connection) -> Result<Vec<UsbController>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let ids_text = s.exec("lspci -D | awk 'tolower($0) ~ /usb controller/ {print $1}'")?;
        let vm_text = s.exec("xe vm-list is-control-domain=false is-a-template=false --minimal")?;
        let vms = ids(&vm_text);
        let mut controllers = Vec::new();
        for pci_id in ids_text.lines().map(str::trim).filter(|value| !value.is_empty()) {
            let driver = s.exec(&format!("lspci -D -s {} -k | awk -F': ' '/Kernel driver in use/ {{print $2; exit}}'", q(pci_id))).unwrap_or_default();
            let mut owner = String::new();
            let mut owner_uuid = String::new();
            let mut attachment_status = "Host controlled".to_string();
            for vm in &vms {
                let assigned = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(vm))).unwrap_or_default();
                if assigned.split(',').any(|entry| entry.trim().ends_with(pci_id)) {
                    owner = s.exec(&format!("xe vm-param-get uuid={} param-name=name-label", q(vm))).unwrap_or_default();
                    owner_uuid = (*vm).to_string();
                    let state = s.exec(&format!("xe vm-param-get uuid={} param-name=power-state", q(vm)))?;
                    attachment_status = if state.trim() == "running" {
                        if controller_in_running_domain(&s, vm, pci_id)? {
                            "Present in running VM; guest USB detection not verified".into()
                        } else { "Saved assignment only; not present in running VM".into() }
                    } else { format!("Saved assignment; VM is {}", state.trim()) };
                    break;
                }
            }
            if owner.is_empty() {
                if driver.trim() == "pciback" { attachment_status = "Reserved from host; no VM assignment".into(); }
                else if !driver.trim().is_empty() { owner = "XCP".into(); }
                else { attachment_status = "No host driver or VM assignment".into(); }
            }
            controllers.push(UsbController { pci_id: pci_id.into(), driver: driver.trim().into(), owner, owner_uuid, attachment_status });
        }
        Ok(controllers)
    }).await.map_err(|e| e.to_string())?
}

fn pci_backend_contains(backend: &str, pci_id: &str) -> bool {
    backend.lines().any(|line| {
        line.trim().starts_with("dev-")
            && line
                .split_once('=')
                .map(|(_, value)| value.trim().trim_matches('"') == pci_id)
                .unwrap_or(false)
    })
}

fn controller_in_running_domain(s: &Ssh, vm_uuid: &str, pci_id: &str) -> Result<bool, String> {
    let domid = s.exec(&format!(
        "xe vm-param-get uuid={} param-name=dom-id",
        q(vm_uuid)
    ))?;
    let domid = domid
        .trim()
        .parse::<u32>()
        .map_err(|_| "Cannot verify the VM's current domain ID.")?;
    if domid == 0 {
        return Err("Refusing to inspect the host as a guest VM.".into());
    }
    let backend = s.exec(&format!(
        "xenstore-ls {} 2>/dev/null || true",
        q(&format!("/local/domain/0/backend/pci/{domid}"))
    ))?;
    Ok(pci_backend_contains(&backend, pci_id))
}

#[tauri::command]
async fn attach_usb_device(
    connection: Connection,
    vm_uuid: String,
    pusb_uuid: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let vm_name = s.exec(&format!("xe vm-param-get uuid={} param-name=name-label", q(&vm_uuid)))?;
        // Check compatibility BEFORE changing assignments or guest power.
        // XCP-ng's VUSB path uses EHCI, not a USB 3.x guest controller.
        let speed = s.exec(&format!("xe pusb-param-get uuid={} param-name=speed", q(&pusb_uuid)))?
            .parse::<f64>().map_err(|_| "Cannot verify this USB device's speed; no changes were made.")?;
        if speed > 480.0 {
            let path = s.exec(&format!("xe pusb-param-get uuid={} param-name=path", q(&pusb_uuid)))?;
            let controller = s.exec(&format!("readlink -f /sys/bus/usb/devices/{} | grep -oE '[0-9a-f]{{4}}:[0-9a-f]{{2}}:[0-9a-f]{{2}}\\.[0-7]' | tail -n 1", q(&path)))?;
            return Err(format!("USB was NOT assigned. This device is connected at {} Mbps, but this XCP-ng direct USB path exposes a USB 2/EHCI bus. The guest cannot receive this SuperSpeed device through that path. Its physical controller is {} (USB path {}). Controller passthrough transfers every device on that controller and requires a separate safety review. Alternatively use Share files read-only for file access. No VM or host was restarted.", speed, controller, path));
        }
        let state = s.exec(&format!("xe vm-param-get uuid={} param-name=power-state", q(&vm_uuid)))?;
        if !state.eq_ignore_ascii_case("halted") {
            return Err(format!("{} needs to be off. Shut it down completely before assigning USB. Its current state is {}. HyperBridge did not shut down or restart anything.", vm_name, state));
        }
        s.exec(&format!("xe pusb-param-set uuid={} passthrough-enabled=true", q(&pusb_uuid)))?;
        let groups = s.exec(&format!("xe usb-group-list PUSB-uuids={} --minimal", q(&pusb_uuid)))?;
        let groups: Vec<&str> = groups.split(',').map(str::trim).filter(|g| !g.is_empty()).collect();
        if groups.len() != 1 { return Err("Could not uniquely resolve this USB device's group; no VM assignment was created.".into()); }
        let group = groups[0];
        let records = s.exec(&format!("xe vusb-list usb-group-uuid={} --minimal", q(group)))?;
        let mut own_record = None;
        for record in records.split(',').map(str::trim).filter(|v| !v.is_empty()) {
            let owner = s.exec(&format!("xe vusb-list uuid={} params=vm-uuid --minimal", q(record)))?;
            if owner != vm_uuid {
                return Err("This USB is assigned to another VM. Release its assignment explicitly before moving it; HyperBridge did not remove another VM's USB.".into());
            }
            own_record = Some(record.to_string());
        }
        s.exec(&format!("xe vm-param-set uuid={} platform:usb=True", q(&vm_uuid)))?;
        let record = match own_record {
            Some(record) => record,
            None => s.exec(&format!("xe vusb-create usb-group-uuid={} vm-uuid={}", q(group), q(&vm_uuid)))?,
        };
        let confirmed = s.exec(&format!("xe vusb-list uuid={} vm-uuid={} usb-group-uuid={} --minimal", q(&record), q(&vm_uuid), q(group)))?;
        if confirmed.trim() != record.trim() || record.trim().is_empty() {
            return Err("XCP-ng did not confirm the saved USB assignment. USB is not verified; refresh its status.".into());
        }
        Ok(format!("Assignment saved and verified for {}. The VM remains off. Start it to attempt attachment; saved configuration is not proof that the guest detects the USB.", vm_name))
    }).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod usb_inventory_tests {
    use super::*;
    #[test]
    fn preserves_unassigned_device_with_empty_fields() {
        let rows = parse_usb_inventory(
            "id\tDisk\tVendor\tSSD\t\ttrue\tfalse\t\t\t4-3.4\t10000.000\t0000:12:00.0\tEND",
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].assigned_vm_uuid, "");
        assert!(!rows[0].direct_supported);
    }
    #[test]
    fn distinguishes_saved_assignment_from_attached() {
        let rows = parse_usb_inventory("id\tDisk\tVendor\tSSD\tserial\ttrue\tfalse\tUbuntu\tvm-id\t1-1\t480\t0000:12:00.0\tEND").unwrap();
        assert_eq!(rows[0].assigned_vm, "Ubuntu");
        assert!(!rows[0].attached);
        assert!(rows[0].direct_supported);
    }
    #[test]
    fn rejects_truncated_inventory_instead_of_hiding_devices() {
        assert!(parse_usb_inventory("id\tDisk\tVendor").is_err());
    }
}

#[tauri::command]
async fn configure_usb_controller_passthrough(
    connection: Connection,
    vm_uuid: String,
    vm_name: String,
    pci_id: String,
    force_move: bool,
) -> Result<GpuPassthroughResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let valid_pci = pci_id.len() == 12
            && pci_id.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
        if !valid_pci { return Err("The selected USB controller has an invalid PCI address.".into()); }
        let found = s.exec(&format!("xe vm-list uuid={} is-control-domain=false is-a-template=false --minimal", q(&vm_uuid)))?;
        if !ids(&found).iter().any(|id| *id == vm_uuid) { return Err(format!("VM '{}' was not found on this XCP-ng host.", vm_name)); }
        let actual_name = s.exec(&format!("xe vm-param-get uuid={} param-name=name-label", q(&vm_uuid)))?;
        if actual_name.trim() != vm_name.trim() { return Err("The VM name changed after selection. Refresh and try again.".into()); }
        let state = s.exec(&format!("xe vm-param-get uuid={} param-name=power-state", q(&vm_uuid)))?;
        let existing = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(&vm_uuid)))?;
        if state.trim().eq_ignore_ascii_case("running") && existing.split(',').any(|entry| entry.trim().ends_with(&pci_id)) {
            if controller_in_running_domain(&s, &vm_uuid, &pci_id)? {
                return Ok(GpuPassthroughResponse { message: format!("Controller {} is already present in {}'s running PCI backend. No changes were needed. This does not verify that Ubuntu has loaded its USB driver or detected a drive on these physical ports.", pci_id, vm_name), assigned: true, reboot_required: false });
            }
            return Err(format!("Controller {} is saved for {}, but is not present in its running PCI backend. Shut the VM down fully before applying. No live changes were made.", pci_id, vm_name));
        }
        if !state.trim().eq_ignore_ascii_case("halted") { return Err(format!("{} needs to be off before PCI passthrough. Its current state is {}.", vm_name, state)); }
        let class = s.exec(&format!("lspci -D -s {} 2>/dev/null", q(&pci_id)))?;
        if !class.to_ascii_lowercase().contains("usb controller") { return Err(format!("{} is not reported as a USB controller. No changes were made.", pci_id)); }
        // Do not silently steal this controller from another guest.
        for other in ids(&s.exec("xe vm-list is-control-domain=false is-a-template=false --minimal")?) {
            let assigned = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(other)))?;
            if other != vm_uuid && assigned.split(',').any(|entry| entry.trim().ends_with(&pci_id)) {
                let owner = s.exec(&format!("xe vm-param-get uuid={} param-name=name-label", q(other)))?;
                if !force_move { return Err(format!("CONTROLLER_ASSIGNED:{}", owner)); }
                let owner_state = s.exec(&format!("xe vm-param-get uuid={} param-name=power-state", q(other)))?;
                if !owner_state.trim().eq_ignore_ascii_case("halted") { return Err(format!("Shut down {} before moving USB controller {}. Its current state is {}.", owner, pci_id, owner_state)); }
                let retained = assigned.split(',').map(str::trim).filter(|entry| !entry.is_empty() && !entry.ends_with(&pci_id)).collect::<Vec<_>>().join(",");
                s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}", q(other), q(&retained)))?;
                let verified_owner = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(other)))?;
                if verified_owner.split(',').any(|entry| entry.trim().ends_with(&pci_id)) { return Err(format!("XCP-ng did not remove controller {} from {}. No destination assignment was made.", pci_id, owner)); }
            }
        }
        let assignable = s.exec("xl pci-assignable-list 2>/dev/null || true")?;
        if !assignable.lines().any(|id| id.trim() == pci_id) {
            let pci = s.exec(&format!("xe pci-list pci-id={} --minimal", q(&pci_id)))?;
            if let Some(pci_uuid) = ids(&pci).first().map(|value| value.to_string()) {
                s.exec(&format!("xe pci-disable-dom0-access uuid={}", q(&pci_uuid)))?;
            } else {
                // Some motherboard xHCI controllers appear in lspci but are omitted
                // from XAPI's PCI objects. XCP-ng's persistent boot parameter is the
                // supported fallback; retain every pre-existing hidden PCI function.
                let current = s.exec("/opt/xensource/libexec/xen-cmdline --get-dom0 xen-pciback.hide 2>/dev/null || true")?;
                let existing = current.trim().strip_prefix("xen-pciback.hide=").unwrap_or(current.trim());
                if !existing.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '(' | ')' | ':' | '.')) {
                    return Err("The existing xen-pciback.hide boot setting could not be parsed safely. No changes were made.".into());
                }
                let needle = format!("({pci_id})");
                let updated = if existing.contains(&needle) { existing.to_string() } else { format!("{existing}{needle}") };
                s.exec(&format!("/opt/xensource/libexec/xen-cmdline --set-dom0 {}", q(&format!("xen-pciback.hide={updated}"))))?;
                let saved = s.exec("/opt/xensource/libexec/xen-cmdline --get-dom0 xen-pciback.hide")?;
                if !saved.contains(&needle) { return Err("XCP-ng did not confirm the persistent controller reservation. No VM assignment was created.".into()); }
            }
            return Ok(GpuPassthroughResponse { message: format!("Reserved USB controller {} from XCP dom0. Restart the XCP-ng host, leave {} off, then press this button again to assign the controller. Every port on this controller will move together.", pci_id, vm_name), assigned: false, reboot_required: true });
        }
        let current = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(&vm_uuid)))?;
        let mut entries: Vec<String> = current.split(',').map(str::trim).filter(|entry| !entry.is_empty() && !entry.ends_with(&pci_id)).map(str::to_string).collect();
        entries.push(format!("0/{pci_id}"));
        s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}", q(&vm_uuid), q(&entries.join(","))))?;
        let verified = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci", q(&vm_uuid)))?;
        if !verified.split(',').any(|entry| entry.trim().ends_with(&pci_id)) { return Err("XCP-ng did not confirm the controller assignment.".into()); }
        Ok(GpuPassthroughResponse { message: format!("Saved and read back controller {} in {}'s PCI configuration. The VM remains off. Start it, then refresh to check its running PCI backend. Guest USB detection has not been verified.", pci_id, vm_name), assigned: true, reboot_required: false })
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn release_usb_controller_to_host(
    connection: Connection,
    pci_id: String,
) -> Result<GpuPassthroughResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = Ssh::new(connection)?;
        let valid_pci = pci_id.len() == 12
            && pci_id.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
        if !valid_pci { return Err("The selected USB controller has an invalid PCI address.".into()); }
        let class = s.exec(&format!("lspci -D -s {} 2>/dev/null", q(&pci_id)))?;
        if !class.to_ascii_lowercase().contains("usb controller") { return Err(format!("{} is not reported as a USB controller. No changes were made.", pci_id)); }

        // Remove this controller from any halted guest while preserving unrelated PCI assignments.
        for vm in ids(&s.exec("xe vm-list is-control-domain=false is-a-template=false --minimal")?) {
            let current = s.exec(&format!("xe vm-param-get uuid={} param-name=other-config param-key=pci 2>/dev/null || true", q(vm)))?;
            if !current.split(',').any(|entry| entry.trim().ends_with(&pci_id)) { continue; }
            let state = s.exec(&format!("xe vm-param-get uuid={} param-name=power-state", q(vm)))?;
            let name = s.exec(&format!("xe vm-param-get uuid={} param-name=name-label", q(vm)))?;
            if !state.eq_ignore_ascii_case("halted") { return Err(format!("Shut down {} before returning USB controller {} to XCP. Its current state is {}.", name, pci_id, state)); }
            let retained = current.split(',').map(str::trim).filter(|entry| !entry.is_empty() && !entry.ends_with(&pci_id)).collect::<Vec<_>>().join(",");
            s.exec(&format!("xe vm-param-set uuid={} other-config:pci={}", q(vm), q(&retained)))?;
        }

        let pci = s.exec(&format!("xe pci-list pci-id={} --minimal", q(&pci_id)))?;
        if let Some(pci_uuid) = ids(&pci).first() {
            let _ = s.exec(&format!("xe pci-enable-dom0-access uuid={}", q(pci_uuid)));
        }
        let current = s.exec("/opt/xensource/libexec/xen-cmdline --get-dom0 xen-pciback.hide 2>/dev/null || true")?;
        let existing = current.trim().strip_prefix("xen-pciback.hide=").unwrap_or(current.trim());
        if !existing.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '(' | ')' | ':' | '.')) {
            return Err("The existing xen-pciback.hide boot setting could not be parsed safely. No changes were made.".into());
        }
        let needle = format!("({pci_id})");
        let updated = existing.replace(&needle, "");
        s.exec(&format!("/opt/xensource/libexec/xen-cmdline --set-dom0 {}", q(&format!("xen-pciback.hide={updated}"))))?;
        Ok(GpuPassthroughResponse {
            message: format!("USB controller {} is designated for XCP. Restart the XCP-ng host so dom0 can reclaim the controller and its ports.", pci_id),
            assigned: false,
            reboot_required: true,
        })
    }).await.map_err(|e| e.to_string())?
}

async fn bridge_console(stream: TcpStream, tunnel_port: u16) -> Result<(), String> {
    let tcp = TcpStream::connect(("127.0.0.1", tunnel_port))
        .await
        .map_err(|e| e.to_string())?;
    let (tcp_in, tcp_out) = tcp.into_split();
    let ws = accept_async(stream).await.map_err(|e| e.to_string())?;
    bridge_display(ws, tcp_in, tcp_out).await
}

async fn bridge_display(
    ws: tokio_tungstenite::WebSocketStream<TcpStream>,
    mut tcp_in: impl tokio::io::AsyncRead + Unpin,
    mut tcp_out: impl tokio::io::AsyncWrite + Unpin,
) -> Result<(), String> {
    let (mut ws_out, mut ws_in) = ws.split();
    let to_tcp = async {
        while let Some(message) = ws_in.next().await {
            match message.map_err(|e| e.to_string())? {
                Message::Binary(data) => {
                    tcp_out.write_all(&data).await.map_err(|e| e.to_string())?
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        Ok::<(), String>(())
    };
    let to_ws = async {
        let mut buf = vec![0u8; 16384];
        loop {
            let n = tcp_in.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            ws_out
                .send(Message::Binary(buf[..n].to_vec().into()))
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    };
    tokio::select! {result=to_tcp=>result,result=to_ws=>result}
}

#[tauri::command]
async fn start_workbench_display(host: std::net::Ipv4Addr, password: String) -> Result<ConsoleProxyResponse, String> {
    let ssh = Ssh::new(Connection {
        host: host.to_string(),
        port: 22,
        username: "wbadmin".into(),
        password,
        expected_fingerprint: String::new(),
    })?;
    let mut args = ssh.base("-p");
    args.extend([
        "-o".into(), "NumberOfPasswordPrompts=1".into(),
        format!("wbadmin@{host}"),
        "sudo -n -u workbench-kiosk /usr/local/bin/workbench-display".into(),
    ]);
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    tauri::async_runtime::spawn(async move {
        let Ok(Ok((stream, _))) = tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept()).await else { return; };
        use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
        let handshake = tokio_tungstenite::accept_hdr_async(stream, |request: &Request, response: Response| {
            let origin = request.headers().get("origin").and_then(|value| value.to_str().ok());
            match origin {
                Some("http://tauri.localhost" | "tauri://localhost" | "http://127.0.0.1:1421") => Ok(response),
                _ => Err(tokio_tungstenite::tungstenite::http::Response::builder()
                    .status(403).body(Some("HyperBridge app origin required".into())).expect("valid response")),
            }
        });
        let Ok(Ok(ws)) = tokio::time::timeout(std::time::Duration::from_secs(5), handshake).await else { return; };
        let mut command = Command::new("ssh.exe");
        command.args(args)
            .env("SSH_ASKPASS", &ssh.askpass)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("DISPLAY", "hyperbridge")
            .env("XCP_CORE_PASSWORD", &ssh.c.password)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut command = tokio::process::Command::from(command);
        command.kill_on_drop(true);
        if let Ok(mut child) = command.spawn() {
            if let (Some(output), Some(input)) = (child.stdout.take(), child.stdin.take()) {
                let _ = bridge_display(ws, output, input).await;
            }
        }
    });
    Ok(ConsoleProxyResponse { port })
}

#[tauri::command]
async fn start_console_proxy(
    connection: Connection,
    vm_uuid: String,
    vm_name: String,
) -> Result<ConsoleProxyResponse, String> {
    let tunnel_port=tauri::async_runtime::spawn_blocking(move||->Result<u16,String>{
  let s=Ssh::new(connection)?;
  // A service can remain "active" after losing its control socket.  Verify
  // XAPI with a real request and perform one bounded recovery before asking
  // the user to restart the host.
  if s.exec("systemctl is-active --quiet xapi.service && xe host-list --minimal >/dev/null").is_err(){
   s.ensure_xapi().map_err(|error|format!("XCP-ng's management service is unavailable. HyperBridge tried one toolstack recovery, but XAPI did not become ready. {error}"))?;
  }
  let valid=vm_uuid.len()==36&&vm_uuid.chars().all(|c|c.is_ascii_hexdigit()||c=='-');let uuid=if valid{vm_uuid}else{let found=s.exec(&format!("xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",q(&vm_name)))?;found.split(',').find(|v|!v.trim().is_empty()).map(str::trim).map(str::to_string).ok_or_else(||format!("VM '{}' was not found.",vm_name))?};
  let state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&uuid)))?;
  if state.eq_ignore_ascii_case("halted"){
   if let Err(first_error)=start_vm_bounded(&s,&uuid){
    let lower=first_error.to_ascii_lowercase();
    let storage_failure=lower.contains("storage_error")||lower.contains("virtual-disk")||lower.contains("unix.enoent")||lower.contains("connect\", \"\"");
    if !storage_failure{return Err(format!("The VM was halted and could not be started automatically. {first_error}"))}
    s.exec("systemctl restart xapi-storage-script.service; for i in $(seq 1 10); do systemctl is-active --quiet xapi-storage-script.service && exit 0; sleep 1; done; exit 1").map_err(|_|format!("XCP-ng's disk service failed and did not recover. The VM was not started. {first_error}"))?;
    start_vm_bounded(&s,&uuid).map_err(|retry_error|format!("XCP-ng's disk service was restarted, but the VM still could not start. {retry_error}"))?;
   }
  }else if !state.eq_ignore_ascii_case("running"){return Err(format!("VM is {state} and cannot open its display yet."))}
  // A guest reboot changes its dom-id and briefly removes its XenStore console
  // entries.  Re-read the dom-id on every attempt instead of retaining a stale
  // value, and support both console locations used by XCP-ng/QEMU versions.
  let mut remote_port=None;
  let mut current_domid=String::new();
  let mut unix_socket=None;
  for _ in 0..20{
   let domid=s.exec(&format!("xe vm-param-get uuid={} param-name=dom-id 2>/dev/null || true",q(&uuid))).unwrap_or_default();
   let domid=domid.trim();
   if !domid.is_empty()&&domid.chars().all(|c|c.is_ascii_digit()){
    current_domid=domid.to_string();
    let candidate=format!("/var/run/xen/vnc-{domid}");
    // Do not trust the pathname alone: a crashed device model leaves a stale
    // Unix socket behind.  A healthy QEMU console immediately returns an RFB
    // protocol banner.
    let probe_code=format!("import socket; s=socket.socket(socket.AF_UNIX); s.settimeout(.7); s.connect({:?}); print(s.recv(12).decode('ascii','ignore'))",candidate);
    let handshake=s.exec(&format!("python3 -c {} 2>/dev/null || true",q(&probe_code))).unwrap_or_default();
    if handshake.trim().starts_with("RFB "){unix_socket=Some(candidate);break}
    let paths=[format!("/local/domain/{domid}/console/vnc-port"),format!("/local/domain/0/backend/vfb/{domid}/0/vnc-port")];
    for path in paths{
     let value=s.exec(&format!("xenstore-read {} 2>/dev/null || true",q(&path))).unwrap_or_default();
     if let Ok(port)=value.trim().parse::<u16>(){
      if port>=5900{
       let probe_code=format!("import socket; s=socket.socket(); s.settimeout(.7); s.connect(('127.0.0.1',{port})); print(s.recv(12).decode('ascii','ignore'))");
       let handshake=s.exec(&format!("python3 -c {} 2>/dev/null || true",q(&probe_code))).unwrap_or_default();
       if handshake.trim().starts_with("RFB "){remote_port=Some(port);break}
      }
     }
    }
   }
   if remote_port.is_some(){break}
   std::thread::sleep(std::time::Duration::from_millis(150));
  }
  // Current XCP-ng builds commonly expose QEMU VNC only as a Unix socket.
  // Bridge that socket on the host when no legacy XenStore TCP port exists.
  if remote_port.is_none(){
   if let Some(socket_path)=unix_socket.or_else(||if current_domid.is_empty(){None}else{Some(format!("/var/run/xen/vnc-{current_domid}"))}){
    let socket_probe=format!("import socket; s=socket.socket(socket.AF_UNIX); s.settimeout(1); s.connect({:?}); print(s.recv(12).decode('ascii','ignore'))",socket_path);
    let socket_banner=s.exec(&format!("python3 -c {} 2>/dev/null || true",q(&socket_probe))).unwrap_or_default();
    if !socket_banner.trim().starts_with("RFB "){
     return Err(format!("{} is running, but its virtual display process is not responding. Restart this VM, then open Remote Desktop again. HyperBridge did not restart the running VM automatically.",vm_name));
    }
    let port_text=s.exec("python3 -c 'import socket; s=socket.socket(); s.bind((\"127.0.0.1\",0)); print(s.getsockname()[1]); s.close()'")?;
    let port=port_text.trim().parse::<u16>().map_err(|_|format!("Invalid host console bridge port: {port_text}"))?;
    let local_bridge=std::env::temp_dir().join(format!("xcp-core-vnc-bridge-{uuid}.py"));
    fs::write(&local_bridge,include_bytes!("../../resources/vnc_bridge.py")).map_err(|e|format!("Cannot prepare VM display bridge: {e}"))?;
    let remote_bridge=format!("/tmp/xcp-core-vnc-bridge-{uuid}.py");
    let upload=s.upload(local_bridge.to_str().ok_or("Invalid display bridge path")?,&remote_bridge);let _=fs::remove_file(&local_bridge);upload?;
    s.exec(&format!("chmod 700 {}; pkill -f {} >/dev/null 2>&1 || true; nohup python3 {} --socket {} --port {} >/tmp/xcp-core-vnc-bridge.log 2>&1 </dev/null &",q(&remote_bridge),q(&format!("^python3 {remote_bridge} ")),q(&remote_bridge),q(&socket_path),port))?;
    for _ in 0..30{
     // Confirm the bridge reaches QEMU, not merely that its TCP listener exists.
     let probe_code=format!("import socket; s=socket.socket(); s.settimeout(.5); s.connect(('127.0.0.1',{port})); print(s.recv(12).decode('ascii','ignore'))");
     let probe_cmd=format!("python3 -c {}",q(&probe_code));
     let ready=s.exec(&probe_cmd).unwrap_or_default();
     if ready.trim().starts_with("RFB "){remote_port=Some(port);break}
     std::thread::sleep(std::time::Duration::from_millis(150));
    }
   }
  }
  let remote_port=remote_port.ok_or_else(||"The VM is running, but its display endpoint is not ready yet. Wait 10 seconds, then open Remote Desktop again.".to_string())?;
  let probe=std::net::TcpListener::bind("127.0.0.1:0").map_err(|e|e.to_string())?;let local_port=probe.local_addr().map_err(|e|e.to_string())?.port();drop(probe);let mut args=s.base("-p");args.extend(["-N".into(),"-L".into(),format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}"),format!("{}@{}",s.c.username,s.c.host)]);let mut cmd=Command::new("ssh.exe");cmd.args(args).env("SSH_ASKPASS",&s.askpass).env("SSH_ASKPASS_REQUIRE","force").env("DISPLAY","xcp-core").env("XCP_CORE_PASSWORD",&s.c.password).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());#[cfg(windows)]cmd.creation_flags(0x08000000);let _child=cmd.spawn().map_err(|e|format!("Cannot create console tunnel: {e}"))?;
  for _ in 0..40{if std::net::TcpStream::connect(("127.0.0.1",local_port)).is_ok(){return Ok(local_port)}std::thread::sleep(std::time::Duration::from_millis(125));}Err("The SSH console tunnel did not open.".into())
 }).await.map_err(|e|e.to_string())??;
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    tauri::async_runtime::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tauri::async_runtime::spawn(async move {
                let _ = bridge_console(stream, tunnel_port).await;
            });
        }
    });
    Ok(ConsoleProxyResponse { port })
}

#[tauri::command]
async fn open_web_console(websocket_port: u16, vm_name: String) -> Result<String, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("Cannot start the web console: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let title = xml(&vm_name);
    let js_name = serde_json::to_string(&vm_name).map_err(|e| e.to_string())?;
    let page = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} · HyperBridge</title><style>*{{box-sizing:border-box}}html,body,#screen{{width:100%;height:100%;margin:0;background:#030912;overflow:hidden}}body{{font-family:Segoe UI,sans-serif;color:#dcecff}}header{{height:48px;display:flex;align-items:center;gap:12px;padding:0 18px;background:#091728;border-bottom:1px solid #20364b}}header b{{font-size:14px}}#state{{margin-left:auto;color:#76e6bd;font-size:12px}}#screen{{height:calc(100% - 48px)}}#screen canvas{{outline:none}}</style></head><body><header><b>HyperBridge · <span id="name"></span></b><span id="state">Loading viewer…</span></header><div id="screen"></div><script type="module">const state=document.getElementById('state');document.getElementById('name').textContent={js_name};import('/novnc/core/rfb.js').then(({{default:RFB}})=>{{state.textContent='Connecting…';const rfb=new RFB(document.getElementById('screen'),'ws://127.0.0.1:{websocket_port}');rfb.scaleViewport=true;rfb.resizeSession=false;rfb.viewOnly=false;rfb.addEventListener('connect',()=>{{state.textContent='Connected';rfb.focus()}});rfb.addEventListener('disconnect',e=>{{state.textContent=e.detail.clean?'Disconnected':'Connection lost'}});rfb.addEventListener('securityfailure',e=>{{state.textContent=e.detail.reason||'Security error'}});setTimeout(()=>{{if(state.textContent==='Connecting…')state.textContent='VM display did not respond'}},12000)}}).catch(error=>{{state.textContent='Viewer failed to load';console.error(error)}});</script></body></html>"#
    );
    let novnc_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../node_modules/@novnc/novnc");
    tauri::async_runtime::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0u8; 4096];
            let count = stream.read(&mut request).await.unwrap_or(0);
            let first = String::from_utf8_lossy(&request[..count])
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            let request_path = first
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .split('?')
                .next()
                .unwrap_or("/");
            let (asset, status, mime) = if request_path == "/" {
                (
                    page.as_bytes().to_vec(),
                    "200 OK",
                    "text/html; charset=utf-8",
                )
            } else if let Some(relative) = request_path.strip_prefix("/novnc/") {
                if relative.split('/').any(|part| part == "..") {
                    (b"Invalid path".to_vec(), "400 Bad Request", "text/plain")
                } else {
                    match fs::read(novnc_root.join(relative)) {
                        Ok(bytes) => (
                            bytes,
                            "200 OK",
                            if relative.ends_with(".js") {
                                "text/javascript; charset=utf-8"
                            } else if relative.ends_with(".css") {
                                "text/css"
                            } else {
                                "application/octet-stream"
                            },
                        ),
                        Err(_) => (b"Not found".to_vec(), "404 Not Found", "text/plain"),
                    }
                }
            } else {
                (b"Not found".to_vec(), "404 Not Found", "text/plain")
            };
            let response=format!("HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",asset.len());
            if stream.write_all(response.as_bytes()).await.is_ok() {
                let _ = stream.write_all(&asset).await;
            }
        }
    });
    let url = format!("http://127.0.0.1:{port}/");
    let mut browser = Command::new("rundll32.exe");
    browser
        .args(["url.dll,FileProtocolHandler", &url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    browser.creation_flags(0x08000000);
    browser
        .spawn()
        .map_err(|e| format!("Cannot open the browser: {e}"))?;
    Ok(url)
}

#[tauri::command]
async fn install_windows_unattended(
    connection: Connection,
    vm_uuid: String,
    vm_name: String,
    username: String,
    password: String,
    computer_name: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let s=Ssh::new(connection)?;let valid_uuid=vm_uuid.len()==36&&vm_uuid.chars().all(|c|c.is_ascii_hexdigit()||c=='-');let vm_uuid=if valid_uuid{vm_uuid}else{let found=s.exec(&format!("xe vm-list name-label={} is-control-domain=false is-a-template=false --minimal",q(&vm_name)))?;found.split(',').find(|v|!v.trim().is_empty()).map(str::trim).map(str::to_string).ok_or_else(||format!("VM '{}' was not found on XCP-ng. Reconnect and verify that it still exists.",vm_name))?};
 let user=xml(&username);let pass=xml(&password);let pc=xml(&computer_name);
 let answer=format!(r#"<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend">
 <settings pass="windowsPE">
  <component name="Microsoft-Windows-International-Core-WinPE" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State"><SetupUILanguage><UILanguage>en-US</UILanguage></SetupUILanguage><InputLocale>0409:00000409</InputLocale><SystemLocale>en-US</SystemLocale><UILanguage>en-US</UILanguage><UserLocale>en-US</UserLocale></component>
  <component name="Microsoft-Windows-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
   <DiskConfiguration><Disk wcm:action="add"><DiskID>0</DiskID><WillWipeDisk>true</WillWipeDisk><CreatePartitions><CreatePartition wcm:action="add"><Order>1</Order><Type>EFI</Type><Size>260</Size></CreatePartition><CreatePartition wcm:action="add"><Order>2</Order><Type>MSR</Type><Size>16</Size></CreatePartition><CreatePartition wcm:action="add"><Order>3</Order><Type>Primary</Type><Extend>true</Extend></CreatePartition></CreatePartitions><ModifyPartitions><ModifyPartition wcm:action="add"><Order>1</Order><PartitionID>1</PartitionID><Format>FAT32</Format><Label>System</Label></ModifyPartition><ModifyPartition wcm:action="add"><Order>2</Order><PartitionID>3</PartitionID><Format>NTFS</Format><Label>Windows</Label><Letter>C</Letter></ModifyPartition></ModifyPartitions></Disk><WillShowUI>OnError</WillShowUI></DiskConfiguration>
   <ImageInstall><OSImage><InstallFrom><MetaData wcm:action="add"><Key>/IMAGE/NAME</Key><Value>Windows 11 Pro</Value></MetaData></InstallFrom><InstallTo><DiskID>0</DiskID><PartitionID>3</PartitionID></InstallTo><WillShowUI>OnError</WillShowUI></OSImage></ImageInstall>
   <UserData><AcceptEula>true</AcceptEula><FullName>{user}</FullName><Organization>HyperBridge</Organization><ProductKey><Key>W269N-WFGWX-YVC9B-4J6C9-T83GX</Key><WillShowUI>Never</WillShowUI></ProductKey></UserData>
   <RunSynchronous><RunSynchronousCommand wcm:action="add"><Order>1</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassTPMCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand><RunSynchronousCommand wcm:action="add"><Order>2</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassSecureBootCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand><RunSynchronousCommand wcm:action="add"><Order>3</Order><Path>reg add HKLM\SYSTEM\Setup\LabConfig /v BypassRAMCheck /t REG_DWORD /d 1 /f</Path></RunSynchronousCommand></RunSynchronous>
  </component>
 </settings>
 <settings pass="specialize"><component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"><ComputerName>{pc}</ComputerName><TimeZone>Eastern Standard Time</TimeZone><RegisteredOwner>{user}</RegisteredOwner></component></settings>
 <settings pass="oobeSystem">
  <component name="Microsoft-Windows-International-Core" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"><InputLocale>0409:00000409</InputLocale><SystemLocale>en-US</SystemLocale><UILanguage>en-US</UILanguage><UserLocale>en-US</UserLocale></component>
  <component name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State"><OOBE><HideEULAPage>true</HideEULAPage><HideLocalAccountScreen>true</HideLocalAccountScreen><HideOnlineAccountScreens>true</HideOnlineAccountScreens><HideWirelessSetupInOOBE>true</HideWirelessSetupInOOBE><NetworkLocation>Work</NetworkLocation><ProtectYourPC>3</ProtectYourPC></OOBE><UserAccounts><LocalAccounts><LocalAccount wcm:action="add"><Name>{user}</Name><DisplayName>{user}</DisplayName><Group>Administrators</Group><Password><Value>{pass}</Value><PlainText>true</PlainText></Password></LocalAccount></LocalAccounts></UserAccounts><AutoLogon><Enabled>true</Enabled><Username>{user}</Username><Password><Value>{pass}</Value><PlainText>true</PlainText></Password><LogonCount>1</LogonCount></AutoLogon><FirstLogonCommands><SynchronousCommand wcm:action="add"><Order>1</Order><Description>Enable Remote Desktop</Description><CommandLine>cmd /c reg add "HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server" /v fDenyTSConnections /t REG_DWORD /d 0 /f</CommandLine></SynchronousCommand><SynchronousCommand wcm:action="add"><Order>2</Order><Description>Enable RDP firewall</Description><CommandLine>cmd /c netsh advfirewall firewall set rule group="remote desktop" new enable=Yes</CommandLine></SynchronousCommand><SynchronousCommand wcm:action="add"><Order>3</Order><Description>Install OpenSSH Server</Description><CommandLine>powershell.exe -NoProfile -ExecutionPolicy Bypass -Command &quot;Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0&quot;</CommandLine></SynchronousCommand><SynchronousCommand wcm:action="add"><Order>4</Order><Description>Enable OpenSSH Server</Description><CommandLine>powershell.exe -NoProfile -ExecutionPolicy Bypass -Command &quot;Set-Service sshd -StartupType Automatic; Start-Service sshd; New-NetFirewallRule -Name sshd -DisplayName 'OpenSSH Server' -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22 -ErrorAction SilentlyContinue&quot;</CommandLine></SynchronousCommand></FirstLogonCommands></component>
 </settings>
</unattend>"#);
 let local=std::env::temp_dir().join(format!("xcp-core-unattend-{vm_uuid}.iso"));make_answer_iso(&local,answer.as_bytes())?;
 let iso_name=format!("xcp-core-unattend-{vm_uuid}.iso");let remote_iso=format!("/var/opt/xcp-core/isos/{iso_name}");
 let result=(||->Result<String,String>{
  let state=s.exec(&format!("xe vm-param-get uuid={} param-name=power-state",q(&vm_uuid)))?;if state.eq_ignore_ascii_case("running"){s.exec(&format!("xe vm-shutdown uuid={} force=true",q(&vm_uuid)))?;}
  // Locate the actual Windows DVD and ignore answer DVDs from earlier attempts.
  // Starting without this check drops the VM into the UEFI shell.
  let find_installer=format!("for b in $(xe vbd-list vm-uuid={} type=CD --minimal | tr ',' ' '); do v=$(xe vbd-param-get uuid=\"$b\" param-name=vdi-uuid 2>/dev/null); [ -z \"$v\" ] && continue; n=$(xe vdi-param-get uuid=\"$v\" param-name=name-label 2>/dev/null); case \"$n\" in xcp-core-unattend-*) continue;; esac; echo \"$b\"; break; done",q(&vm_uuid));
  let installer_vbd=s.exec(&find_installer)?;let installer_vbd=installer_vbd.trim();
  if installer_vbd.is_empty(){return Err("The Windows installer ISO is not mounted on this VM. Return to VM Setup, select the Windows ISO, and create the VM again.".into())}
  s.exec(&format!("xe vbd-param-set uuid={} bootable=true",q(installer_vbd)))?;
  s.exec("mkdir -p /var/opt/xcp-core/isos")?;s.upload(local.to_str().ok_or("Invalid temporary answer-ISO path")?,&remote_iso)?;
  let isr=s.exec("xe sr-list name-label='XCP Core ISOs' --minimal")?;if isr.is_empty(){return Err("HyperBridge ISO storage was not found.".into())}s.exec(&format!("xe sr-scan uuid={}",q(&isr)))?;
  let avdi=s.exec(&format!("xe vdi-list sr-uuid={} name-label={} --minimal",q(&isr),q(&iso_name)))?;if avdi.is_empty(){return Err("The unattended answer ISO was created but XCP-ng did not discover it.".into())}
  let old=s.exec(&format!("xe vbd-list vm-uuid={} userdevice=4 --minimal",q(&vm_uuid)))?;if !old.is_empty(){for id in old.split(',').filter(|v|!v.is_empty()){let _=s.exec(&format!("xe vbd-destroy uuid={}",q(id)));}}
  let answer_vbd=s.exec(&format!("xe vbd-create vm-uuid={} vdi-uuid={} device=4 type=CD mode=RO bootable=false",q(&vm_uuid),q(&avdi)))?;
  // Xen boot letters are d=CD and c=disk. Start from installation media,
  // then return to disk-first before Windows performs its automatic reboots.
  s.exec(&format!("xe vm-param-set uuid={} HVM-boot-policy='BIOS order' HVM-boot-params:order=dc",q(&vm_uuid)))?;start_vm_bounded(&s,&vm_uuid)?;
  let switch_boot=format!("sleep 300; xe vm-param-set uuid={} HVM-boot-policy='BIOS order' HVM-boot-params:order=cd",q(&vm_uuid));let _=s.exec(&format!("nohup sh -c {} >/dev/null 2>&1 &",q(&switch_boot)));
  let cleanup=format!("sleep 3600; xe vbd-eject uuid={} >/dev/null 2>&1 || true; xe vbd-destroy uuid={} >/dev/null 2>&1 || true; rm -f {}; xe sr-scan uuid={} >/dev/null 2>&1 || true",q(&answer_vbd),q(&answer_vbd),q(&remote_iso),q(&isr));let _=s.exec(&format!("nohup sh -c {} >/dev/null 2>&1 &",q(&cleanup)));
  Ok("VM running · unattended answer media attached · Windows Setup boot requested".into())
 })();let _=fs::remove_file(local);result
 }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn install_godlike_driver() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let script=&fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/driver/x7")).map_err(|_| "Optional resource missing: driver/x7. Supply this asset locally; it is not included in the public source distribution.")?;
 let r8125=&fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/driver/r8125-module-9.018.00-1.xcpng8.3.x86_64.rpm")).map_err(|_| "Optional resource missing: driver/r8125-module-9.018.00-1.xcpng8.3.x86_64.rpm. Supply this asset locally; it is not included in the public source distribution.")?;
 let r8126=&fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/driver/r8126-module-10.018.00-1.xcpng8.3.x86_64.rpm")).map_err(|_| "Optional resource missing: driver/r8126-module-10.018.00-1.xcpng8.3.x86_64.rpm. Supply this asset locally; it is not included in the public source distribution.")?;
 let mut p=Command::new("powershell.exe");p.args(["-NoProfile","-NonInteractive","-Command","(Get-Volume | Where-Object FileSystemLabel -eq 'Ventoy' | Select-Object -First 1 -ExpandProperty DriveLetter)"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());#[cfg(windows)]p.creation_flags(0x08000000);
 let out=p.output().map_err(|e|format!("Cannot locate Ventoy USB: {e}"))?;if !out.status.success(){return Err(format!("Cannot locate Ventoy USB: {}",String::from_utf8_lossy(&out.stderr).trim()))}
 let letter=String::from_utf8_lossy(&out.stdout).trim().to_string();if letter.len()!=1||!letter.chars().all(|c|c.is_ascii_alphabetic()){return Err("Ventoy USB was not found. Connect it and try again.".into())}
 let root=PathBuf::from(format!("{}:\\",letter));fs::write(root.join("x7"),script).map_err(|e|format!("Cannot write x7: {e}"))?;
 fs::write(root.join("r8125-module-9.018.00-1.xcpng8.3.x86_64.rpm"),r8125).map_err(|e|format!("Cannot write r8125 driver: {e}"))?;
 fs::write(root.join("r8126-module-10.018.00-1.xcpng8.3.x86_64.rpm"),r8126).map_err(|e|format!("Cannot write r8126 driver: {e}"))?;
 Ok(format!("x7 and both driver RPMs were copied to {}:\\",letter))
}).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn share_usb_readonly(
    connection: Connection,
    vm_uuid: String,
    pusb_uuid: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
 let host=connection.host.clone();let s=Ssh::new(connection)?;let serial=s.exec(&format!("xe pusb-param-get uuid={} param-name=serial",q(&pusb_uuid)))?;if serial.trim().is_empty(){return Err("This USB device has no serial number, so its storage disk cannot be identified safely.".into())}
 let group=s.exec(&format!("xe usb-group-list PUSB-uuids={} --minimal",q(&pusb_uuid)))?;if let Some(group)=group.split(',').find(|v|!v.trim().is_empty()).map(str::trim){let vusbs=s.exec(&format!("xe vusb-list vm-uuid={} usb-group-uuid={} --minimal",q(&vm_uuid),q(group))).unwrap_or_default();for vusb in vusbs.split(',').map(str::trim).filter(|v|!v.is_empty()){let _=s.exec(&format!("xe vusb-unplug uuid={} >/dev/null 2>&1 || true; xe vusb-destroy uuid={}",q(vusb),q(vusb)));}}
 s.exec(&format!("xe pusb-param-set uuid={} passthrough-enabled=false",q(&pusb_uuid)))?;std::thread::sleep(std::time::Duration::from_secs(2));
 let disk=s.exec(&format!("lsblk -dn -o NAME,SERIAL | awk -v serial={} '$2==serial {{print \"/dev/\"$1; exit}}'",q(serial.trim())))?;if disk.trim().is_empty(){return Err(format!("The USB storage disk with serial {} was not found by XCP-ng.",serial.trim()))}let partition=s.exec(&format!("lsblk -nrpo NAME,TYPE {} | awk '$2==\"part\" {{print $1; exit}}'",q(disk.trim())))?;let source=if partition.trim().is_empty(){disk.trim()}else{partition.trim()};
 let safe_serial:String=serial.chars().filter(|c|c.is_ascii_alphanumeric()||*c=='-'||*c=='_').collect();let mount=format!("/mnt/xcp-core-usb-{}",if safe_serial.is_empty(){"drive"}else{&safe_serial});s.exec(&format!("mkdir -p {}; mountpoint -q {} || mount -o ro {} {}",q(&mount),q(&mount),q(source),q(&mount))).map_err(|e|format!("Could not mount the USB drive read-only. {e}"))?;
 let port_text=s.exec("python3 -c 'import socket; s=socket.socket(); s.bind((\"0.0.0.0\",0)); print(s.getsockname()[1]); s.close()'")?;let port=port_text.trim().parse::<u16>().map_err(|_|"Could not allocate a USB sharing port.")?;let log=format!("/tmp/xcp-core-usb-share-{port}.log");s.exec(&format!("cd {}; nohup python3 -m http.server {} --bind 0.0.0.0 >{} 2>&1 </dev/null &",q(&mount),port,q(&log)))?;let _=s.exec(&format!("iptables -C INPUT -p tcp --dport {} -j ACCEPT >/dev/null 2>&1 || iptables -I INPUT -p tcp --dport {} -j ACCEPT",port,port));std::thread::sleep(std::time::Duration::from_millis(700));let ready=s.exec(&format!("python3 -c {}",q(&format!("import urllib.request; urllib.request.urlopen('http://127.0.0.1:{port}/',timeout=2).read(1); print('yes')"))))?;if ready.trim()!="yes"{return Err("The USB was mounted, but its read-only file server did not start.".into())}Ok(format!("http://{}:{}/",host,port))
 }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
async fn build_bridge_artifact(kind: String, output_dir: String, trusted_computer_target: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = PathBuf::from(output_dir);
        if !output.is_dir() {
            return Err("Choose an existing output folder.".into());
        }
        match kind.as_str() {
            "pc" => {
                let destination = output.join("PC Bridge 1.0.7.exe");
                fs::write(
                    &destination,
                    &fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/bridges/pc/PC Bridge 1.0.7.exe")).map_err(|_| "Optional resource missing: bridges/pc/PC Bridge 1.0.7.exe. Supply this asset locally; it is not included in the public source distribution.")?,
                )
                .map_err(|e| {
                    format!("Could not export the integrated PC Bridge executable: {e}")
                })?;
                let socket = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("Could not inspect this computer's LAN address: {e}"))?;
                let route_target = if trusted_computer_target.trim().is_empty() { "1.1.1.1" } else { trusted_computer_target.trim() };
                socket.connect(format!("{route_target}:9")).map_err(|e| format!("Could not determine the LAN route to {route_target}: {e}"))?;
                let address = socket.local_addr().map_err(|e| format!("Could not read this computer's LAN address: {e}"))?.ip();
                if !address.is_ipv4() || address.is_loopback() || address.is_unspecified() {
                    return Err("Could not determine this computer's LAN IPv4 address.".into());
                }
                let config = output.join("PC Bridge 1.0.7.json");
                fs::write(&config, serde_json::to_vec_pretty(&serde_json::json!({ "trustedComputerIpv4": address.to_string() })).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("Could not write the PC Bridge address configuration: {e}"))?;
                Ok(format!("{} (trusted computer {})", destination.display(), address))
            }
            "linux" => {
                let destination = output.join("Linux Bridge");
                fs::create_dir_all(&destination)
                    .map_err(|e| format!("Could not create the Linux Bridge folder: {e}"))?;
                let files: [(&str, &[u8]); 4] = [
                    (
                        "lb.sh",
                        include_bytes!("../../resources/bridges/linux/Linux-Bridge-Setup.sh"),
                    ),
                    (
                        "Run Linux Bridge Setup.desktop",
                        include_bytes!(
                            "../../resources/bridges/linux/Run Linux Bridge Setup.desktop"
                        ),
                    ),
                    (
                        "README.txt",
                        include_bytes!("../../resources/bridges/linux/README.txt"),
                    ),
                    (
                        "linux-bridge-icon.png",
                        include_bytes!("../../resources/bridges/linux/linux-bridge-icon.png"),
                    ),
                ];
                for (name, content) in files {
                    fs::write(destination.join(name), content)
                        .map_err(|e| format!("Could not export {name}: {e}"))?;
                }
                Ok(destination.display().to_string())
            }
            _ => Err("Unknown bridge type.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

fn provision(app: AppHandle, c: ProvisionConfig) -> Result<ProvisionResponse, String> {
    let s = Ssh::new(c.connection.clone())?;
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 2,
            message: "Connected securely to XCP-ng".into(),
        },
    );
    s.exec("hostname")?;
    let fp = s.fingerprint()?;
    if !c.connection.expected_fingerprint.is_empty() && fp != c.connection.expected_fingerprint {
        return Err(format!("SSH host fingerprint changed: {fp}"));
    }
    s.ensure_virtual_disk_service()?;
    let local = Path::new(&c.iso_path);
    let f = local
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or("Invalid ISO filename")?;
    s.exec("mkdir -p /var/opt/xcp-core/isos")?;
    let remote = format!("/var/opt/xcp-core/isos/{f}");
    let local_size = fs::metadata(local)
        .map_err(|e| format!("Could not read the selected ISO: {e}"))?
        .len();
    let remote_size = s
        .exec(&format!("stat -c %s -- {} 2>/dev/null || echo 0", q(&remote)))?
        .lines()
        .last()
        .unwrap_or("0")
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    let already_uploaded = remote_size == local_size && local_size > 0;
    if !already_uploaded {
        // A failed SCP leaves a same-name partial ISO behind. It is safe to
        // discard because it cannot be registered or used as installation media.
        if remote_size > 0 {
            s.exec(&format!("rm -f -- {}", q(&remote)))?;
        }
        let available = s
            .exec("df -PB1 /var/opt/xcp-core/isos | awk 'NR==2 {print $4}'")?
            .trim()
            .parse::<u64>()
            .unwrap_or(0);
        let reserve = 256_u64 * 1024 * 1024;
        if available < local_size.saturating_add(reserve) {
            let needed_gib = local_size as f64 / 1024_f64.powi(3);
            let available_gib = available as f64 / 1024_f64.powi(3);
            return Err(format!(
                "XCP-ng does not have enough system-disk space for this ISO. The installer is {needed_gib:.1} GiB, but only {available_gib:.1} GiB is free in /var/opt/xcp-core/isos. Remove an unused installer ISO from XCP-ng, then try again."
            ));
        }
    }
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 8,
            message: if already_uploaded { "Using the installer already stored on XCP-ng…".into() } else { "Uploading installer to XCP-ng…".into() },
        },
    );
    if !already_uploaded {
        if let Err(error) = s.upload(&c.iso_path, &remote) {
            let _ = s.exec(&format!("rm -f -- {}", q(&remote)));
            return Err(error);
        }
    }
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 72,
            message: "Registering installation media".into(),
        },
    );
    let mut isr = s.exec("xe sr-list name-label='XCP Core ISOs' --minimal")?;
    if isr.is_empty() {
        isr=s.exec("xe sr-create name-label='XCP Core ISOs' type=iso content-type=iso device-config:location=/var/opt/xcp-core/isos device-config:legacy_mode=true")?;
    }
    s.exec(&format!("xe sr-scan uuid={}", q(&isr)))?;
    let iv = s.exec(&format!(
        "xe vdi-list sr-uuid={} name-label={} --minimal",
        q(&isr),
        q(f)
    ))?;
    if iv.is_empty() {
        return Err("ISO uploaded, but XCP-ng did not discover it".into());
    }
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 80,
            message: "Creating virtual machine".into(),
        },
    );
    let vm = s.exec(&format!(
        "xe vm-install template-uuid={} new-name-label={} sr-uuid={}",
        q(&c.template_uuid),
        q(&c.vm_name),
        q(&c.storage_uuid)
    ))?;
    let configured = (|| -> Result<(), String> {
        // Templates can carry a cores-per-socket value that is incompatible with
        // the requested vCPU count (for example, 3 vCPUs with 2 cores/socket).
        // One core per socket is valid for every selectable vCPU count.
        s.exec(&format!(
            "xe vm-param-set uuid={} platform:cores-per-socket=1",
            q(&vm)
        ))?;
        let m = c.memory_gib * 1024 * 1024 * 1024;
        s.exec(&format!("xe vm-param-set uuid={} VCPUs-max={} VCPUs-at-startup={} memory-static-max={} memory-dynamic-max={} memory-dynamic-min={} memory-static-min={}",q(&vm),c.vcpus,c.vcpus,m,m,m,m))?;
        s.exec(&format!(
            "xe vm-param-set uuid={} HVM-boot-params:firmware={} platform:secureboot={}",
            q(&vm),
            q(&c.firmware),
            c.secure_boot
        ))?;
        if c.firmware == "uefi" {
            s.exec(&format!(
                "xe vm-param-set uuid={} platform:device-model=qemu-upstream-uefi",
                q(&vm)
            ))?;
        }
        let d = s.exec(&format!(
            "xe vbd-list vm-uuid={} type=Disk userdevice=0 params=vdi-uuid --minimal",
            q(&vm)
        ))?;
        if d.is_empty() {
            let nd = s.exec(&format!(
                "xe vdi-create name-label={} sr-uuid={} virtual-size={} type=user",
                q(&format!("{} system disk", c.vm_name)),
                q(&c.storage_uuid),
                c.disk_gib * 1024 * 1024 * 1024
            ))?;
            s.exec(&format!(
                "xe vbd-create vm-uuid={} vdi-uuid={} device=0 type=Disk mode=RW bootable=true",
                q(&vm),
                q(&nd)
            ))?;
        } else {
            s.exec(&format!(
                "xe vdi-resize uuid={} disk-size={}",
                q(&d),
                c.disk_gib * 1024 * 1024 * 1024
            ))?;
        }
        let vf = s.exec(&format!("xe vif-list vm-uuid={} --minimal", q(&vm)))?;
        if vf.is_empty() {
            s.exec(&format!(
                "xe vif-create vm-uuid={} network-uuid={} device=0",
                q(&vm),
                q(&c.network_uuid)
            ))?;
        } else {
            s.exec(&format!(
                "xe vif-move uuid={} network-uuid={}",
                q(vf.split(',').next().unwrap_or("")),
                q(&c.network_uuid)
            ))?;
        }
        let cd = s.exec(&format!("xe vbd-list vm-uuid={} type=CD --minimal", q(&vm)))?;
        if cd.is_empty() {
            s.exec(&format!(
                "xe vbd-create vm-uuid={} vdi-uuid={} device=3 type=CD mode=RO bootable=true",
                q(&vm),
                q(&iv)
            ))?;
        } else {
            let cd = cd
                .split(',')
                .find(|id| !id.trim().is_empty())
                .map(str::trim)
                .ok_or("The VM CD drive could not be identified")?;
            s.exec(&format!("xe vbd-eject uuid={} >/dev/null 2>&1 || true; xe vbd-insert uuid={} vdi-uuid={}; xe vbd-param-set uuid={} bootable=true",q(cd),q(cd),q(&iv),q(cd)))?;
        }
        s.exec(&format!(
            "xe vm-param-set uuid={} HVM-boot-policy='BIOS order' HVM-boot-params:order=dc",
            q(&vm)
        ))?;
        if c.vtpm {
            s.exec(&format!("xe vtpm-create vm-uuid={}", q(&vm)))?;
        }
        Ok(())
    })();
    if let Err(e) = configured {
        return Err(format!(
            "VM {vm} was created but configuration stopped: {e}"
        ));
    }
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 94,
            message: "Starting the virtual machine (up to 90 seconds)…".into(),
        },
    );
    if c.auto_start {
        start_vm_bounded(&s, &vm)?;
    }
    let _ = app.emit(
        "transfer-progress",
        Progress {
            percent: 100,
            message: "Deployment complete".into(),
        },
    );
    Ok(ProvisionResponse {
        vm_uuid: vm,
        vm_name: c.vm_name,
        started: c.auto_start,
    })
}
#[tauri::command]
async fn provision_vm(
    app: AppHandle,
    config: ProvisionConfig,
) -> Result<ProvisionResponse, String> {
    tauri::async_runtime::spawn_blocking(move || provision(app, config))
        .await
        .map_err(|e| e.to_string())?
}

fn omnirig_resource(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let bundled = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("omnirig")
        .join(name);
    if bundled.is_file() {
        return Ok(bundled);
    }
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("resources")
        .join("omnirig")
        .join(name);
    if development.is_file() {
        return Ok(development);
    }
    Err(format!(
        "The integrated OmniRig resource is missing: {name}"
    ))
}

fn omnirig_key(app: &AppHandle) -> Result<PathBuf, String> {
    let _ = app;
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let destination = std::env::var_os("HYPERBRIDGE_SSH_KEY").map(PathBuf::from)
        .or_else(|| profile.map(|p| p.join(".ssh/computer_bridge_ed25519")).filter(|p| p.is_file()))
        .or_else(|| local.map(|p| p.join("HyperBridge/OmniRig/windows11ai_ed25519")).filter(|p| p.is_file()))
        .filter(|p| p.is_file())
        .ok_or("Configure your own SSH key using HYPERBRIDGE_SSH_KEY and authorize its public key on the guest. Private keys are never bundled with HyperBridge.")?;
    #[cfg(windows)]
    {
        let username = std::env::var("USERNAME").map_err(|_| "USERNAME is unavailable")?;
        let output = Command::new("icacls.exe")
            .arg(&destination)
            .args([
                "/inheritance:r",
                "/grant:r",
                &format!("{username}:F"),
                "/grant",
                "SYSTEM:F",
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "Could not secure the OmniRig SSH key: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    Ok(destination)
}

fn omnirig_ssh_args(flag: &str, guest: &OmniRigGuest, key: Option<&PathBuf>) -> Vec<String> {
    let mut args = vec![
        flag.into(),
        guest.port.to_string(),
        "-o".into(),
        "ConnectTimeout=10".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
    ];
    if let Some(key) = key {
        args.extend([
            "-i".into(),
            key.to_string_lossy().into_owned(),
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "IdentitiesOnly=yes".into(),
            "-o".into(),
            "PreferredAuthentications=publickey".into(),
        ]);
    } else {
        args.extend([
            "-o".into(),
            "PreferredAuthentications=password".into(),
            "-o".into(),
            "PubkeyAuthentication=no".into(),
        ]);
    }
    args
}

fn run_omnirig_command(
    program: &str,
    args: &[String],
    guest: &OmniRigGuest,
    askpass: &Path,
    input: Option<&str>,
) -> Result<std::process::Output, String> {
    use std::io::Write;
    let mut command = Command::new(program);
    command
        .args(args)
        .env("SSH_ASKPASS", askpass)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env("DISPLAY", "hyperbridge")
        .env("XCP_CORE_PASSWORD", &guest.password)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Cannot start {program}: {e}"))?;
    if let (Some(value), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(value.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_ubuntu_rig(app: AppHandle, guest: OmniRigGuest) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() { return Err("Enter the Ubuntu VM address and username.".into()); }
        if guest.port == 0 { return Err("Enter a valid SSH port.".into()); }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with the Ubuntu VM");
        let key = omnirig_key(&app)?;
        let askpass = std::env::temp_dir().join(format!("hyperbridge-omnirig-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let mut selected_key = None;
        let mut ssh_args = omnirig_ssh_args("-p", &guest, Some(&key));
        let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push("mkdir -p /tmp/omnirig".into());
        let keyed = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
        if keyed.status.success() { selected_key = Some(key); }
        else {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Ubuntu rejected the integrated OmniRig SSH key: {}", String::from_utf8_lossy(&keyed.stderr).trim())); }
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut password_prepare = ssh_args.clone(); password_prepare.push(destination.clone()); password_prepare.push("mkdir -p /tmp/omnirig".into());
            let output = run_omnirig_command("ssh.exe", &password_prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to {}@{}: {}", guest.username, guest.host, String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let sudo_probe = if guest.password.is_empty() { "sudo -n true" } else { "sudo -S -p '' true" };
        let mut probe = ssh_args.clone(); probe.push(destination.clone()); probe.push(sudo_probe.into());
        let probe_input = if guest.password.is_empty() { None } else { Some(format!("{}\n", guest.password)) };
        let elevated = run_omnirig_command("ssh.exe", &probe, &guest, &askpass, probe_input.as_deref())?;
        if !elevated.status.success() {
            let _ = fs::remove_file(&askpass);
            if guest.password.is_empty() {
                return Err("SSH connected successfully, but Ubuntu requires Jon's password for sudo. Enter the Ubuntu account password in the OmniRig password field and try again.".into());
            }
            return Err(format!("SSH connected, but Ubuntu rejected the password for sudo: {}", String::from_utf8_lossy(&elevated.stderr).trim()));
        }
        for name in ["Ubuntu-Rig-1.sh", "cline-autostart-1.0.0.vsix", "cline-steer-1.0.0.vsix"] {
            activity(&format!("$ scp {name} -> /tmp/omnirig/{name}"));
            let source = omnirig_resource(&app, name)?;
            let mut args = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            args.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            args.push(format!("{destination}:/tmp/omnirig/{name}"));
            let output = run_omnirig_command("scp.exe", &args, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not transfer {name}: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let username = guest.username.replace('\'', "");
        let unit = format!("hyperbridge-omnirig-{}", OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed));
        // Run the installer as a managed systemd service. It is no longer tied
        // to this SSH session and automatically restarts after a failure.
        let service = format!("systemd-run --quiet --wait --collect --unit='{}' --property=Restart=on-failure --property=RestartSec=15 /tmp/omnirig/Ubuntu-Rig-1.sh '{}'", unit, username);
        let remote = if guest.password.is_empty() { format!("chmod +x /tmp/omnirig/Ubuntu-Rig-1.sh && sudo -n {service}") } else { format!("chmod +x /tmp/omnirig/Ubuntu-Rig-1.sh && sudo -S -p '' {service}") };
        let mut run = ssh_args; run.push(destination); run.push(remote);
        let sudo_input = if guest.password.is_empty() { None } else { Some(format!("{}\n", guest.password)) };
        activity("$ ssh: chmod installer and launch the managed OmniRig systemd service");
        let output = run_omnirig_command("ssh.exe", &run, &guest, &askpass, sudo_input.as_deref())?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Ubuntu Rig installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        let summary = String::from_utf8_lossy(&output.stdout);
        Ok(format!("Ubuntu Rig installed successfully on {}.\n{}", guest.host, summary.trim()))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ubuntu_rig_status(guest: OmniRigGuest) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
        let key = PathBuf::from(base).join("HyperBridge").join("OmniRig").join("windows11ai_ed25519");
        if !key.is_file() { return Ok("Preparing secure connection…".into()); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-status-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\nexit /b 1\r\n").map_err(|e| e.to_string())?;
        let mut args = omnirig_ssh_args("-p", &guest, Some(&key));
        args.push(format!("{}@{}", guest.username.trim(), guest.host.trim()));
        args.push("if pgrep -f 'ollama pull gpt-oss:20b' >/dev/null; then echo 'Downloading AI model · gpt-oss:20b'; elif pgrep -f 'apt-get|dpkg' >/dev/null; then echo 'Installing Ubuntu system packages'; elif pgrep -f 'Ubuntu-Rig-1.sh' >/dev/null; then if ! command -v code >/dev/null; then echo 'Installing Visual Studio Code'; elif ! command -v docker >/dev/null; then echo 'Installing Docker and build tools'; elif ! command -v ollama >/dev/null; then echo 'Installing Ollama'; else echo 'Configuring Cline and development services'; fi; elif systemctl list-units --all --plain --no-legend 'hyperbridge-omnirig-*' 2>/dev/null | grep -q 'activating'; then echo 'Installer stopped · automatic restart pending'; elif ollama list 2>/dev/null | grep -q 'gpt-oss:20b'; then echo 'Ubuntu Rig installation complete'; else echo 'Waiting for installer status'; fi".into());
        let output = run_omnirig_command("ssh.exe", &args, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Ok("Installer is running · status connection pending…".into()); }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_inference_benchmark(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() { return Err("Enter the Ubuntu VM address and username.".into()); }
        let key = omnirig_key(&app)?;
        let askpass = std::env::temp_dir().join(format!("hyperbridge-benchmark-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let prepare_command = "mkdir -p \"$HOME/.local/share/hyperbridge\" \"$HOME/Desktop\"";
        let mut selected_key = None;
        let mut ssh_args = omnirig_ssh_args("-p", &guest, Some(&key));
        let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.into());
        let keyed = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
        if keyed.status.success() { selected_key = Some(key); }
        else {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Ubuntu rejected the integrated SSH key: {}", String::from_utf8_lossy(&keyed.stderr).trim())); }
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut password_prepare = ssh_args.clone(); password_prepare.push(destination.clone()); password_prepare.push(prepare_command.into());
            let output = run_omnirig_command("ssh.exe", &password_prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to Ubuntu: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        for (resource_name, remote_name) in [("inference-benchmarking.py", "inference-benchmarking.py"), ("Inference Benchmarking.desktop", "Inference-Benchmarking.desktop")] {
            let source = omnirig_resource(&app, resource_name)?;
            let mut args = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            args.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            args.push(format!("{destination}:.local/share/hyperbridge/{remote_name}"));
            let output = run_omnirig_command("scp.exe", &args, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Benchmark transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let mut finish = ssh_args;
        finish.push(destination);
        finish.push("chmod +x \"$HOME/.local/share/hyperbridge/inference-benchmarking.py\" \"$HOME/.local/share/hyperbridge/Inference-Benchmarking.desktop\" && mkdir -p \"$HOME/Desktop\" \"$HOME/.local/share/applications\" && cp \"$HOME/.local/share/hyperbridge/Inference-Benchmarking.desktop\" \"$HOME/Desktop/Inference Benchmarking.desktop\" && cp \"$HOME/.local/share/hyperbridge/Inference-Benchmarking.desktop\" \"$HOME/.local/share/applications/inference-benchmarking.desktop\" && chmod +x \"$HOME/Desktop/Inference Benchmarking.desktop\" \"$HOME/.local/share/applications/inference-benchmarking.desktop\" && gio set \"$HOME/Desktop/Inference Benchmarking.desktop\" metadata::trusted true 2>/dev/null; update-desktop-database \"$HOME/.local/share/applications\" 2>/dev/null || true; panel=$(pgrep -x budgie-panel | head -1); if [ -n \"$panel\" ]; then while IFS= read -r -d '' item; do case \"$item\" in DISPLAY=*|WAYLAND_DISPLAY=*|XDG_RUNTIME_DIR=*|DBUS_SESSION_BUS_ADDRESS=*) export \"$item\";; esac; done < \"/proc/$panel/environ\"; fi; pkill -f '^/usr/bin/org.buddiesofbudgie.budgie-desktop-view$' 2>/dev/null || true; nohup /usr/bin/org.buddiesofbudgie.budgie-desktop-view >/tmp/hyperbridge-desktop-view.log 2>&1 </dev/null &".into());
        let output = run_omnirig_command("ssh.exe", &finish, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Could not create the Ubuntu desktop launcher: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Inference Benchmarking was installed on the Ubuntu desktop. Double-click it to run three measured Ollama tests.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_inference_benchmark(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() { return Err("Enter the Windows VM address and username.".into()); }
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer = omnirig_key(&app)?;
        if !keys.contains(&installer) { keys.push(installer); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-win-benchmark-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory.replace('\'', "''"));
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() {
                let _ = fs::remove_file(&askpass);
                let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let lower = detail.to_ascii_lowercase();
                if lower.contains("timed out") || lower.contains("no route to host") {
                    return Err(format!("Windows at {} did not answer on SSH port {}. Verify this VM's address with ipconfig, then run PC Bridge > Enable SSH inside the VM and try again.", guest.host, guest.port));
                }
                if lower.contains("connection refused") {
                    return Err(format!("Windows at {} is reachable, but OpenSSH Server is not running. Run PC Bridge > Enable SSH inside the VM and try again.", guest.host));
                }
                return Err(format!("Could not connect to Windows: {detail}"));
            }
        }
        let source = omnirig_resource(&app, "Inference-Benchmarking.ps1")?;
        let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
        copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/Inference-Benchmarking.ps1", guest.username));
        let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
        if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Benchmark transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        let shortcut_script = format!(r#"$script='{}\Inference-Benchmarking.ps1';$desktop=[Environment]::GetFolderPath('Desktop');$link=(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $desktop 'Inference Benchmarking.lnk'));$link.TargetPath='powershell.exe';$link.Arguments='-NoLogo -NoExit -ExecutionPolicy Bypass -File "'+$script+'"';$link.WorkingDirectory='{}';$link.IconLocation='%SystemRoot%\System32\perfmon.exe,0';$link.Save()"#, directory, directory);
        let encoded: Vec<u8> = shortcut_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut finish = ssh_args; finish.push(destination); finish.push(format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded)));
        let output = run_omnirig_command("ssh.exe", &finish, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Could not create the Windows desktop shortcut: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Inference Benchmarking was installed on the Windows desktop. Double-click it to run three measured Ollama tests.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_qwen_image(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-qwen-image-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Qwen-Image-2.1", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory.replace('\'', "''"));
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() {
                let _ = fs::remove_file(&askpass);
                let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let lower = detail.to_ascii_lowercase();
                if lower.contains("timed out") || lower.contains("no route to host") {
                    return Err(format!("Windows at {} did not answer on SSH port {}. Verify this VM's address with ipconfig, then run PC Bridge > Enable SSH inside the VM and try again.", guest.host, guest.port));
                }
                if lower.contains("connection refused") {
                    return Err(format!("Windows at {} is reachable, but OpenSSH Server is not running. Run PC Bridge > Enable SSH inside the VM and try again.", guest.host));
                }
                return Err(format!("Could not connect to Windows: {detail}"));
            }
        }
        for name in ["Install-Qwen-Image-2.1.ps1", "qwen-image-2.1.py", "Start-Windows-Rig-2.ps1", "omnirig-rig-home.py"] {
            activity(&format!("$ scp {name} -> Windows Rig 2 workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Qwen-Image-2.1/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Qwen-Image installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"& '{}\Install-Qwen-Image-2.1.ps1'"#, directory.replace('\'', "''"));
        let install_script = format!("try {{ {install_script} }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}");
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ powershell: validate NVIDIA GPU and available storage");
        activity("$ powershell: install Git, Python 3.12, and Microsoft Visual C++ Runtime");
        activity("$ pip: install CUDA PyTorch, Transformers, Accelerate, and Diffusers");
        activity("$ python: validate imports, CUDA availability, and the assigned GPU");
        activity("$ powershell: create the Windows Rig 2 web shortcut in Desktop\\Rig Setup");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Qwen-Image 2.1 installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Windows Rig 2 was installed. Open Desktop\\Rig Setup\\Windows Rig 2; the 33 GB model downloads on first use.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_qwen_gguf(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-qwen-gguf-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Qwen-GGUF-Windows", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() {
                let _ = fs::remove_file(&askpass);
                return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim()));
            }
        }
        for name in ["Install-Qwen-GGUF-Windows.ps1", "qwen-gguf-windows.py", "qwen-gguf-addon-server.py", "Start-Qwen-GGUF-Windows.ps1", "omnirig-rig-home.py"] {
            activity(&format!("$ scp {name} -> Qwen GGUF Windows workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Qwen-GGUF-Windows/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Qwen GGUF installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"& '{}\Install-Qwen-GGUF-Windows.ps1'"#, directory);
        let install_script = format!("try {{ {install_script} }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}");
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ powershell: validate NVIDIA GPU and 40 GB free storage");
        activity("$ powershell: install the stable-diffusion.cpp CUDA runtime");
        activity("$ download: Q4_K_M denoiser, Qwen 2.1 VAE, and Q4_K_XL text encoder");
        activity("$ powershell: create the Qwen GGUF Windows web shortcut in Desktop\\Rig Setup");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Qwen GGUF Windows installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Qwen GGUF Windows was installed. Open it from the Desktop\\Rig Setup folder.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_qwen_27b_q4km(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-qwen-27b-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Qwen-Q4KM-27B-Windows", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() {
                let _ = fs::remove_file(&askpass);
                return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim()));
            }
        }
        for name in ["Install-Qwen-Q4KM-27B-Windows.ps1", "Start-Qwen-Q4KM-27B-Windows.ps1"] {
            activity(&format!("$ scp {name} -> Qwen Q4_K_M (27B) workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Qwen-Q4KM-27B-Windows/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Qwen 27B installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        activity("$ powershell: validate NVIDIA GPU, 32 GB RAM, and 40 GB free storage");
        activity("$ download: install the latest llama.cpp CUDA 12 runtime");
        activity("$ download: Qwen3.8-27B Q4_K_M model (17.77 GB) and vision projector");
        activity("$ llama.cpp: enable automatic GPU fitting, Flash Attention, Q8 KV cache, and MTP");
        activity("$ powershell: create the desktop web launcher in Desktop\\Rig Setup");
        let remote_script = format!(r#"powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{}\Install-Qwen-Q4KM-27B-Windows.ps1""#, directory);
        let mut install = ssh_args.clone(); install.push(destination.clone()); install.push(remote_script);
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        if !output.status.success() {
            let mut read_error = ssh_args; read_error.push(destination); read_error.push(format!(r#"powershell.exe -NoProfile -NonInteractive -Command "Get-Content -Raw -ErrorAction SilentlyContinue '{}\install-error.txt'""#, directory));
            let detail = run_omnirig_command("ssh.exe", &read_error, &guest, &askpass, None).ok().map(|value| String::from_utf8_lossy(&value.stdout).trim().to_string()).filter(|value| !value.is_empty()).unwrap_or_else(|| String::from_utf8_lossy(&output.stderr).trim().to_string());
            let _ = fs::remove_file(&askpass);
            return Err(format!("Qwen Q4_K_M (27B) Windows installation failed: {detail}"));
        }
        let _ = fs::remove_file(&askpass);
        Ok("Qwen Q4_K_M (27B) Windows was installed. Open it from Desktop\\Rig Setup or its desktop web page.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_trellis2(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-trellis2-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Trellis-2-Windows", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() {
                let _ = fs::remove_file(&askpass);
                return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim()));
            }
        }
        for name in ["Install-Trellis-2-Windows.ps1", "Start-Trellis-2-Windows.ps1"] {
            activity(&format!("$ scp {name} -> Trellis 2 Windows workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Trellis-2-Windows/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Trellis 2 installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"try {{ & '{}\Install-Trellis-2-Windows.ps1' }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}"#, directory);
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ preflight: check whether Trellis 2 Windows is already installed");
        activity("$ powershell: validate NVIDIA GPU, VRAM, and 80 GB free storage before downloading");
        activity("$ download: Windows-optimized TRELLIS.2 CUDA runtime");
        activity("$ powershell: extract runtime and create the Trellis 2 Windows desktop shortcut");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Trellis 2 Windows installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(message) = stdout.lines().find_map(|line| line.trim().strip_prefix("HB_ALREADY_INSTALLED=")) {
            return Ok(message.to_string());
        }
        Ok("Trellis 2 Windows was installed. Open its desktop shortcut; the first launch completes the large model download and opens the image-to-3D interface.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_flux2_klein4b(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-flux2-klein-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Flux-2-Klein-4B", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        for name in ["Install-Flux-2-Klein-4B.ps1", "Start-Flux-2-Klein-4B.ps1", "flux2-klein-server.py"] {
            activity(&format!("$ scp {name} -> Flux 2 Klein (4B) workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Flux-2-Klein-4B/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Flux installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"try {{ & '{}\Install-Flux-2-Klein-4B.ps1' }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}"#, directory);
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ preflight: check NVIDIA GPU, 13 GB VRAM, and 45 GB free storage");
        activity("$ pip: install CUDA PyTorch and the Flux 2 Klein Diffusers runtime");
        activity("$ download: black-forest-labs/FLUX.2-klein-4B official model");
        activity("$ powershell: create the desktop HTML page and Rig Setup launcher");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Flux 2 Klein (4B) installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Flux 2 Klein (4B) was installed. Open its HTML page or Rig Setup shortcut from the Windows desktop.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_kicad_ai(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-kicad-ai-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\KiCad-AI-Rig", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        for name in ["Install-KiCad-AI-Rig.ps1", "Start-KiCad-AI-Rig.ps1", "kicad-ai-server.py"] {
            activity(&format!("$ scp {name} -> KiCad AI Rig (8B) workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/KiCad-AI-Rig/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("KiCad AI Rig (8B) transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        // Invoke the script as a file. Its trap writes a plain-text diagnostic to
        // install-error.txt, avoiding PowerShell's CLIXML serialization entirely.
        let installer_path = format!(r#"{}\Install-KiCad-AI-Rig.ps1"#, directory);
        let mut install = ssh_args.clone();
        install.push(destination.clone());
        install.push(format!(r#"powershell.exe -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{}""#, installer_path));
        activity("$ preflight: check 20 GB free storage and existing engineering tools");
        activity("$ winget: install or verify KiCad, Python, and Ollama");
        activity("$ pip: create an isolated SKiDL environment");
        activity("$ ollama: install the local Qwen3 8B engineering assistant");
        activity("$ powershell: create the Desktop Rig Setup launcher");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        if !output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut detail = stdout
                .lines()
                .rev()
                .find(|line| line.contains("OmniRig installer error:") && !line.contains("CLIXML") && !line.contains("<Objs"))
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string);
            if detail.is_none() {
                let error_path = format!(r#"{}\install-error.txt"#, directory);
                let read_error_script = format!(r#"if (Test-Path -LiteralPath '{}') {{ [Console]::Out.Write((Get-Content -LiteralPath '{}' -Raw)) }}"#, error_path, error_path);
                let error_encoded: Vec<u8> = read_error_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
                let mut read_error = ssh_args;
                read_error.push(destination);
                read_error.push(format!("powershell.exe -NoLogo -NoProfile -NonInteractive -OutputFormat Text -EncodedCommand {}", b64(&error_encoded)));
                if let Ok(error_output) = run_omnirig_command("ssh.exe", &read_error, &guest, &askpass, None) {
                    let saved = String::from_utf8_lossy(&error_output.stdout).trim().to_string();
                    if !saved.is_empty() && !saved.starts_with("#< CLIXML") { detail = Some(saved); }
                }
            }
            let detail = detail.unwrap_or_else(|| {
                    let plain = stderr.trim();
                    if plain.is_empty() || plain.starts_with("#< CLIXML") {
                        "The Windows installer stopped without returning readable details. Retry once; HyperBridge will read the saved installer report if it stops again.".to_string()
                    } else {
                        plain.to_string()
                    }
                });
            let _ = fs::remove_file(&askpass);
            return Err(format!("KiCad AI Rig (8B) installation failed: {detail}"));
        }
        let _ = fs::remove_file(&askpass);
        Ok("KiCad AI Rig (8B) was installed. Open Desktop\\Rig Setup\\KiCad AI Rig (8B) to create and validate board projects.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_windows_rigify(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with Windows OpenSSH");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-rigify-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Rigify", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            activity("$ ssh: test PC Bridge public-key authentication");
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            activity("$ ssh: public key rejected; try saved Windows credentials");
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        for name in ["Install-Rigify-Windows.ps1", "Install-TokenRig-Windows.ps1", "Run-TokenRig-Windows.ps1", "Start-Rigify-Windows.ps1", "hyperbridge-rigify.py", "tokenrig-motion-pack.py"] {
            activity(&format!("$ scp {name} -> Rigify workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Rigify/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Rigify installer transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"try {{ & '{}\Install-Rigify-Windows.ps1' }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}"#, directory);
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ preflight: check 10 GB free storage and detect Blender");
        activity("$ blender: enable the bundled Rigify workflow for Trellis GLB files");
        activity("$ powershell: create the Rig Setup launcher and desktop guide");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Rigify installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        Ok("Rigify was installed. Open Desktop\\Rig Setup\\Rigify and follow the numbered Blender panel.".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_qwen_gguf_windows_addon(
    app: AppHandle,
    guest: OmniRigGuest,
) -> Result<OmniRigAddonResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() {
            return Err("Enter the Windows VM address and username.".into());
        }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate with the selected Windows VM");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-qwen-addon-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let directory = format!(r"C:\Users\{}\AppData\Local\HyperBridge\OmniRig\Qwen-GGUF-Windows", guest.username);
        let prepare_script = format!(r#"New-Item -ItemType Directory -Force -Path '{}' | Out-Null"#, directory);
        let encoded: Vec<u8> = prepare_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let prepare_command = format!("powershell.exe -NoProfile -NonInteractive -EncodedCommand {}", b64(&encoded));
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut prepare = candidate.clone(); prepare.push(destination.clone()); prepare.push(prepare_command.clone());
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("Windows rejected the PC Bridge and OmniRig SSH keys. Re-run Enable SSH in PC Bridge. {last_error}")); }
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut prepare = ssh_args.clone(); prepare.push(destination.clone()); prepare.push(prepare_command);
            let output = run_omnirig_command("ssh.exe", &prepare, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to Windows: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        for name in ["Install-Qwen-GGUF-Windows-Addon.ps1", "qwen-gguf-addon-server.py"] {
            activity(&format!("$ scp {name} -> Qwen GGUF Windows workspace"));
            let source = omnirig_resource(&app, name)?;
            let mut copy = omnirig_ssh_args("-P", &guest, selected_key.as_ref());
            copy.push(source.to_string_lossy().trim_start_matches(r"\\?\").to_string());
            copy.push(format!("{destination}:C:/Users/{}/AppData/Local/HyperBridge/OmniRig/Qwen-GGUF-Windows/{name}", guest.username));
            let output = run_omnirig_command("scp.exe", &copy, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Qwen GGUF add-on transfer failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let install_script = format!(r#"try {{ & '{}\Install-Qwen-GGUF-Windows-Addon.ps1' }} catch {{ [Console]::Error.WriteLine(('OmniRig installer error: ' + $_.Exception.Message)); exit 1 }}"#, directory);
        let encoded: Vec<u8> = install_script.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        let mut install = ssh_args; install.push(destination); install.push(format!("powershell.exe -NoLogo -NonInteractive -OutputFormat Text -ExecutionPolicy Bypass -EncodedCommand {}", b64(&encoded)));
        activity("$ powershell: install the Qwen Android PWA service");
        activity("$ tailscale: verify private-network connection and HTTPS Serve");
        let output = run_omnirig_command("ssh.exe", &install, &guest, &askpass, None)?;
        let _ = fs::remove_file(&askpass);
        if !output.status.success() { return Err(format!("Qwen GGUF Windows Addon installation failed: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let url = stdout.lines().find_map(|line| line.trim().strip_prefix("HB_ADDON_URL=")).unwrap_or("").to_string();
        let auth_url = stdout.lines().find_map(|line| line.trim().strip_prefix("HB_TAILSCALE_AUTH=")).unwrap_or("").to_string();
        let message = if !url.is_empty() { "Qwen GGUF Windows Addon is ready. Scan the QR code from Android while connected to your Tailscale network." } else if !auth_url.is_empty() { "Tailscale needs its one-time sign-in. Open the sign-in link, authorize this VM, then install the add-on again." } else { "The add-on files were installed, but Tailscale did not return a phone URL. Open Tailscale inside the VM and verify that it is connected." }.to_string();
        Ok(OmniRigAddonResponse { message, url, auth_url })
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn uninstall_omnirig_component(
    app: AppHandle,
    guest: OmniRigGuest,
    component: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let allowed = ["windows", "windows2", "windowsgguf", "qwen27bq4km", "flux2klein4b", "trellis2windows", "rigify", "kicadai", "ubuntu", "qwen-gguf-windows-addon"];
        if !allowed.contains(&component.as_str()) { return Err("Unknown OmniRig component; nothing was removed.".into()); }
        if guest.host.trim().is_empty() || guest.username.trim().is_empty() { return Err("Enter the VM address and username.".into()); }
        let activity = |message: &str| { let _ = app.emit("omnirig-activity", serde_json::json!({ "message": message })); };
        activity("$ ssh: authenticate before uninstalling the selected component");
        let mut guest = guest;
        if let Some(short) = guest.username.rsplit(['\\', '/']).next() { guest.username = short.to_string(); }
        if let Some(short) = guest.username.strip_prefix(".\\") { guest.username = short.to_string(); }
        let mut keys = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let bridge = PathBuf::from(profile).join(".ssh").join("computer_bridge_ed25519");
            if bridge.is_file() { keys.push(bridge); }
        }
        let installer_key = omnirig_key(&app)?;
        if !keys.contains(&installer_key) { keys.push(installer_key); }
        let askpass = std::env::temp_dir().join(format!("hyperbridge-uninstall-{}-{}.cmd", std::process::id(), OMNIRIG_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)));
        fs::write(&askpass, "@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[Console]::Out.Write($env:XCP_CORE_PASSWORD)\"\r\n").map_err(|e| e.to_string())?;
        let destination = format!("{}@{}", guest.username.trim(), guest.host.trim());
        let mut selected_key = None;
        let mut ssh_args = Vec::new();
        let mut last_error = String::new();
        for key in &keys {
            let candidate = omnirig_ssh_args("-p", &guest, Some(key));
            let mut probe = candidate.clone(); probe.push(destination.clone()); probe.push("echo __HB_READY__".into());
            let output = run_omnirig_command("ssh.exe", &probe, &guest, &askpass, None)?;
            if output.status.success() { selected_key = Some(key.clone()); ssh_args = candidate; break; }
            last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        }
        if selected_key.is_none() {
            if guest.password.is_empty() { let _ = fs::remove_file(&askpass); return Err(format!("The VM rejected HyperBridge's SSH keys. {last_error}")); }
            ssh_args = omnirig_ssh_args("-p", &guest, None);
            let mut probe = ssh_args.clone(); probe.push(destination.clone()); probe.push("echo __HB_READY__".into());
            let output = run_omnirig_command("ssh.exe", &probe, &guest, &askpass, None)?;
            if !output.status.success() { let _ = fs::remove_file(&askpass); return Err(format!("Could not connect to the selected VM: {}", String::from_utf8_lossy(&output.stderr).trim())); }
        }
        let (remote, input, label) = if component == "ubuntu" {
            let username = guest.username.replace('\'', "");
            let script = format!(r#"set -e
home_dir=$(getent passwd {user} | cut -d: -f6)
ollama rm gpt-oss:20b >/dev/null 2>&1 || true
rm -f /etc/systemd/system/ollama.service.d/omnirig.conf
systemctl daemon-reload
rm -f "$home_dir/Desktop/Visual Studio Code.desktop" "$home_dir/Documents/.clinerules"
rm -rf "$home_dir/Documents/.vscode" "$home_dir/.cline/data/settings"
runuser -u {user} -- code --uninstall-extension saoudrizwan.claude-dev >/dev/null 2>&1 || true
runuser -u {user} -- code --uninstall-extension ms-azuretools.vscode-docker >/dev/null 2>&1 || true
runuser -u {user} -- code --uninstall-extension ms-vscode-remote.remote-containers >/dev/null 2>&1 || true
rm -rf /tmp/omnirig
echo 'Ubuntu Rig managed model and configuration removed; shared development tools were preserved.'"#, user=q(&username));
            let encoded=b64(script.as_bytes());
            let command=if guest.password.is_empty(){format!("echo {} | base64 -d | sudo -n bash",q(&encoded))}else{format!("echo {} | base64 -d | sudo -S -p '' bash",q(&encoded))};
            (command, if guest.password.is_empty(){None}else{Some(format!("{}\n",guest.password))}, "Ubuntu Rig")
        } else {
            let script = match component.as_str() {
                "qwen-gguf-windows-addon" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-GGUF-Windows'; schtasks.exe /End /TN 'HyperBridge Qwen GGUF Addon' 2>$null | Out-Null; schtasks.exe /Delete /TN 'HyperBridge Qwen GGUF Addon' /F 2>$null | Out-Null; Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*qwen-gguf-addon-server.py*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force}; $ts=Join-Path $env:ProgramFiles 'Tailscale\tailscale.exe'; if(Test-Path $ts){$status=(& $ts serve status 2>&1|Out-String);if($status -like '*127.0.0.1:8765*'){& $ts serve off|Out-Null}}; Remove-Item (Join-Path $root 'qwen-gguf-addon-server.py'),(Join-Path $root 'Install-Qwen-GGUF-Windows-Addon.ps1'),(Join-Path $root 'addon-config.json') -Force -ErrorAction SilentlyContinue"#,
                "windowsgguf" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-GGUF-Windows'; $desktop=[Environment]::GetFolderPath('Desktop'); $archive=Join-Path ([Environment]::GetFolderPath('MyPictures')) 'Qwen GGUF Windows'; if(Test-Path (Join-Path $root 'phone-outputs')){New-Item -ItemType Directory -Force $archive|Out-Null; Move-Item (Join-Path $root 'phone-outputs\*') $archive -Force -ErrorAction SilentlyContinue}; schtasks.exe /End /TN 'HyperBridge Qwen GGUF Addon' 2>$null|Out-Null; schtasks.exe /Delete /TN 'HyperBridge Qwen GGUF Addon' /F 2>$null|Out-Null; Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*Qwen-GGUF-Windows*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force}; $ts=Join-Path $env:ProgramFiles 'Tailscale\tailscale.exe'; if(Test-Path $ts){$status=(& $ts serve status 2>&1|Out-String);if($status -like '*127.0.0.1:8765*'){& $ts serve off|Out-Null}}; Remove-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -ErrorAction SilentlyContinue; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Qwen GGUF Windows.lnk'),(Join-Path $desktop 'Qwen GGUF Windows.url'),(Join-Path $desktop 'Qwen GGUF Windows.html'),(Join-Path $desktop 'Rig Setup\Qwen GGUF Windows.lnk') -Force -ErrorAction SilentlyContinue"#,
                "qwen27bq4km" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Q4KM-27B-Windows'; $desktop=[Environment]::GetFolderPath('Desktop'); Stop-ScheduledTask -TaskName 'HyperBridge Qwen Q4_K_M 27B Windows' -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskName 'HyperBridge Qwen Q4_K_M 27B Windows' -Confirm:$false -ErrorAction SilentlyContinue; Get-CimInstance Win32_Process | Where-Object {$_.Name -eq 'llama-server.exe' -and $_.CommandLine -like '*Qwen3.8-27B-Q4_K_M.gguf*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue}; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Qwen Q4_K_M (27B) Windows.html'),(Join-Path $desktop 'Rig Setup\Qwen Q4_K_M (27B) Windows.lnk') -Force -ErrorAction SilentlyContinue"#,
                "flux2klein4b" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Flux-2-Klein-4B'; $desktop=[Environment]::GetFolderPath('Desktop'); Stop-ScheduledTask -TaskName 'HyperBridge Flux 2 Klein (4B)' -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskName 'HyperBridge Flux 2 Klein (4B)' -Confirm:$false -ErrorAction SilentlyContinue; Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*flux2-klein-server.py*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue}; Remove-NetFirewallRule -DisplayName 'HyperBridge Flux 2 Klein (4B)' -ErrorAction SilentlyContinue; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Flux 2 Klein (4B).html'),(Join-Path $desktop 'Rig Setup\Flux 2 Klein (4B).lnk') -Force -ErrorAction SilentlyContinue"#,
                "trellis2windows" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Trellis-2-Windows'; $desktop=[Environment]::GetFolderPath('Desktop'); Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*Trellis-2-Windows*' -or $_.CommandLine -like '*run-gradio.bat*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue}; Remove-NetFirewallRule -DisplayName 'HyperBridge Trellis 2 Windows' -ErrorAction SilentlyContinue; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Trellis 2 Windows.lnk'),(Join-Path $desktop 'Trellis 2 Windows.url'),(Join-Path $desktop 'Trellis 2 Windows.html'),(Join-Path $desktop 'Rig Setup\Trellis 2 Windows.lnk') -Force -ErrorAction SilentlyContinue"#,
                "rigify" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Rigify'; $desktop=[Environment]::GetFolderPath('Desktop'); Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Rigify.html'),(Join-Path $desktop 'Rig Setup\Rigify.lnk') -Force -ErrorAction SilentlyContinue; Remove-Item 'HKCU:\Software\Classes\hyperbridge-rigify' -Recurse -Force -ErrorAction SilentlyContinue"#,
                "kicadai" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\KiCad-AI-Rig'; $desktop=[Environment]::GetFolderPath('Desktop'); Stop-ScheduledTask -TaskName 'HyperBridge KiCad AI Rig (8B)' -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskName 'HyperBridge KiCad AI Rig (8B)' -Confirm:$false -ErrorAction SilentlyContinue; Stop-ScheduledTask -TaskName 'HyperBridge Ollama Service' -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskName 'HyperBridge Ollama Service' -Confirm:$false -ErrorAction SilentlyContinue; Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*kicad-ai-server.py*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue}; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'KiCad AI Rig.html'),(Join-Path $desktop 'KiCad AI Rig (8B).html'),(Join-Path $desktop 'Rig Setup\KiCad AI Rig.lnk'),(Join-Path $desktop 'Rig Setup\KiCad AI Rig (8B).lnk') -Force -ErrorAction SilentlyContinue"#,
                "windows2" => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Image-2.1'; $desktop=[Environment]::GetFolderPath('Desktop'); Get-CimInstance Win32_Process | Where-Object {$_.CommandLine -like '*Qwen-Image-2.1*'} | ForEach-Object {Stop-Process -Id $_.ProcessId -Force}; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path $desktop 'Qwen Image 2.1.lnk'),(Join-Path $desktop 'Rig Setup\Windows Rig 2.lnk') -Force -ErrorAction SilentlyContinue"#,
                _ => r#"$root=Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Windows-Rig'; Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue; Remove-Item (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Windows Rig.lnk') -Force -ErrorAction SilentlyContinue"#,
            };
            let encoded:Vec<u8>=script.encode_utf16().flat_map(|unit|unit.to_le_bytes()).collect();
            let label=match component.as_str(){"qwen-gguf-windows-addon"=>"Qwen GGUF Windows Addon","windowsgguf"=>"Qwen GGUF Windows","qwen27bq4km"=>"Qwen Q4_K_M (27B) Windows","flux2klein4b"=>"Flux 2 Klein (4B)","trellis2windows"=>"Trellis 2 Windows","rigify"=>"Rigify","kicadai"=>"KiCad AI Rig (8B)","windows2"=>"Windows Rig 2",_=>"Windows Rig"};
            (format!("powershell.exe -NoLogo -NonInteractive -ExecutionPolicy Bypass -EncodedCommand {}",b64(&encoded)),None,label)
        };
        activity(&format!("$ uninstall: remove {label} managed files and launchers"));
        let mut command=ssh_args;command.push(destination);command.push(remote);
        let output=run_omnirig_command("ssh.exe",&command,&guest,&askpass,input.as_deref())?;
        let _=fs::remove_file(&askpass);
        if !output.status.success(){return Err(format!("{label} uninstall failed: {}",String::from_utf8_lossy(&output.stderr).trim()))}
        Ok(format!("{label} was uninstalled. Generated pictures and shared infrastructure were preserved."))
    }).await.map_err(|e|e.to_string())?
}

fn usb_map_path() -> Result<PathBuf, String> {
    let profile = std::env::var_os("USERPROFILE").ok_or("Windows user profile could not be located.")?;
    let directory = PathBuf::from(profile).join("Documents").join("HyperBridge").join("USB Maps");
    fs::create_dir_all(&directory).map_err(|e| format!("Could not create the USB Maps folder: {e}"))?;
    Ok(directory)
}

#[tauri::command]
fn usb_map_directory() -> Result<String, String> {
    Ok(usb_map_path()?.to_string_lossy().to_string())
}

#[tauri::command]
fn save_usb_map_file(path: String, contents: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if path.extension().and_then(|value| value.to_str()).map(|value| value.eq_ignore_ascii_case("json")) != Some(true) {
        return Err("USB map exports must use the .json file extension.".into());
    }
    fs::write(&path, contents).map_err(|e| format!("Could not save the USB map: {e}"))
}

#[tauri::command]
fn read_usb_map_file(path: String) -> Result<String, String> {
    let path = PathBuf::from(path);
    if path.extension().and_then(|value| value.to_str()).map(|value| value.eq_ignore_ascii_case("json")) != Some(true) {
        return Err("Choose a HyperBridge USB map JSON file.".into());
    }
    fs::read_to_string(&path).map_err(|e| format!("Could not read the USB map: {e}"))
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            discover_pxe_clients,
            prepare_and_start_pxe,
            stop_pxe_server,
            pxe_server_running,
            fire_tv::apply_erics_tv,
            fire_tv::control_fire_tv,
            fire_tv::discover_fire_tv,
            fire_tv::connect_fire_tv,
            fire_tv::install_fire_tv_projectivy,
            pxe_workbench_address,
            pxe_server_progress,
            test_connection,
            recover_xcp_connection,
            list_vms,
            list_running_vms,
            save_server_activity_log,
            finalize_vm_install,
            delete_vm,
            configure_gpu_passthrough,
            gpu_passthrough_status,
            switch_gpu_passthrough,
            undo_gpu_passthrough,
            dashboard_stats,
            create_guest_user,
            list_usb_devices,
            list_live_usb_devices,
            list_usb_controllers,
            attach_usb_device,
            configure_usb_controller_passthrough,
            release_usb_controller_to_host,
            share_usb_readonly,
            build_bridge_artifact,
            save_connection,
            load_connection,
            save_omnirig_guest,
            load_omnirig_guest,
            vm_power,
            vm_keep_off,
            host_power,
            host_status,
            resume_host_vms,
            clear_host_restart_plan,
            start_console_proxy,
            start_workbench_display,
            open_web_console,
            install_windows_unattended,
            install_godlike_driver,
            install_ubuntu_rig,
            ubuntu_rig_status,
            install_inference_benchmark,
            install_windows_inference_benchmark,
            install_windows_qwen_image,
            install_windows_qwen_gguf,
            install_windows_qwen_27b_q4km,
            install_windows_flux2_klein4b,
            install_windows_trellis2,
            install_windows_kicad_ai,
            install_windows_rigify,
            install_qwen_gguf_windows_addon,
            uninstall_omnirig_component,
            usb_map_directory,
            save_usb_map_file,
            read_usb_map_file,
            provision_vm
        ])
        .run(tauri::generate_context!())
        .expect("error while running HyperBridge")
}
