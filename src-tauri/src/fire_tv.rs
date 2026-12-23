use std::net::{Ipv4Addr, UdpSocket};
use tauri::{Emitter, Manager};
use tokio::io::AsyncBufReadExt;

static APPLY_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tauri::command]
pub async fn control_fire_tv(target: Ipv4Addr, action: String) -> Result<String, String> {
    if !target.is_private() { return Err("Enter a local Fire TV IPv4 address.".into()); }
    let _guard = APPLY_LOCK.try_lock().map_err(|_| "A Fire TV operation is already running.")?;
    let serial = format!("{target}:5555");
    let args = match action.as_str() {
        "settings" => vec!["shell", "am", "start", "-a", "tv.projectivy.SETTINGS", "-p", "com.spocky.projengmenu"],
        "up" => vec!["shell", "input", "keyevent", "19"],
        "down" => vec!["shell", "input", "keyevent", "20"],
        "left" => vec!["shell", "input", "keyevent", "21"],
        "right" => vec!["shell", "input", "keyevent", "22"],
        "select" => vec!["shell", "input", "keyevent", "23"],
        "back" => vec!["shell", "input", "keyevent", "4"],
        "refresh" => vec![],
        _ => return Err("Unsupported Fire TV control.".into()),
    };
    async fn run(serial: &str, args: &[&str]) -> Result<String, String> {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(|p| std::path::PathBuf::from(p).join("Android/Sdk/platform-tools/adb.exe"))
            .filter(|p| p.is_file()).unwrap_or_else(|| "adb".into());
        let mut command = tokio::process::Command::new(path);
        command.args(["-s", serial]).args(args).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let output = tokio::time::timeout(std::time::Duration::from_secs(15), command.output())
            .await.map_err(|_| "Fire TV did not respond. Check its connection.")?
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !output.status.success() || text.contains("Error:") || text.contains("Exception") {
            return Err(format!("{text} {}", String::from_utf8_lossy(&output.stderr)));
        }
        Ok(text)
    }
    if !args.is_empty() {
        run(&serial, &args).await?;
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
    }
    let png = run(&serial, &["shell", "screencap -p | base64"]).await?;
    let png: String = png.chars().filter(|c| !c.is_whitespace()).collect();
    if !png.starts_with("iVBORw0KGgo") { return Err("Could not capture the Fire TV screen.".into()); }
    Ok(format!("data:image/png;base64,{png}"))
}

#[tauri::command]
pub async fn apply_erics_tv(app: tauri::AppHandle, target: Ipv4Addr) -> Result<serde_json::Value, String> {
    if !target.is_private() { return Err("Enter a local Fire TV IPv4 address.".into()); }
    let _guard = APPLY_LOCK.try_lock().map_err(|_| "An Eric's TV update is already running.")?;
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("EricTV");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let script = folder.join("Apply-EricsTv.ps1");
    let preset = folder.join("erics-tv-preset.json");
    std::fs::write(&script, include_str!("../../scripts/Apply-EricsTv.ps1")).map_err(|e| e.to_string())?;
    std::fs::write(&preset, include_str!("../../src/erics-tv-preset.json")).map_err(|e| e.to_string())?;
    let adb = std::env::var_os("LOCALAPPDATA")
        .map(|p| std::path::PathBuf::from(p).join("Android/Sdk/platform-tools/adb.exe"))
        .filter(|p| p.is_file()).unwrap_or_else(|| "adb.exe".into());
    let mut command = tokio::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script).arg("-Adb").arg(adb).arg("-Target").arg(target.to_string())
        .arg("-Preset").arg(&preset).kill_on_drop(true)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command.spawn().map_err(|e| format!("Could not start the Projectivy update: {e}"))?;
    let stdout = child.stdout.take().ok_or("Could not read the update log.")?;
    let stderr = child.stderr.take().ok_or("Could not read update errors.")?;
    let errors = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut stream = stderr;
        let mut text = String::new();
        let _ = stream.read_to_string(&mut text).await;
        text
    });
    let operation = async {
        use std::io::Write;
        let mut log = std::fs::File::create(folder.join("last-apply.log")).map_err(|e| e.to_string())?;
        let mut lines = tokio::io::BufReader::new(stdout).lines();
        let mut result = None;
        let mut failure = None;
        while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
            let _ = writeln!(log, "{line}");
            if let Some(json) = line.strip_prefix("RESULT:") {
                result = Some(serde_json::from_str::<serde_json::Value>(json).map_err(|e| e.to_string())?);
            } else if let Some(message) = line.strip_prefix("ERROR:") {
                failure = Some(message.to_owned());
            } else {
                let _ = app.emit("erics-tv-progress", serde_json::json!({"target":target.to_string(),"message":line}));
            }
        }
        let status = child.wait().await.map_err(|e| e.to_string())?;
        if let Some(message) = failure { return Err(message); }
        if !status.success() { return Err("Projectivy update stopped. See the EricTV/last-apply.log file.".into()); }
        result.filter(|r| r.get("applied").and_then(|v| v.as_bool()) == Some(true))
            .ok_or_else(|| "Projectivy did not confirm the layout. It has not been marked as applied.".into())
    };
    match tokio::time::timeout(std::time::Duration::from_secs(600), operation).await {
        Ok(result) => {
            let detail = errors.await.unwrap_or_default();
            result.map_err(|message| if detail.trim().is_empty() { message } else { format!("{message} {}", detail.trim()) })
        }
        Err(_) => {
            let _ = child.kill().await;
            errors.abort();
            Err("The Projectivy update timed out. No success was reported; inspect the TV before retrying.".into())
        }
    }
}

#[cfg(test)]
mod device_checks {
    #[tokio::test]
    #[ignore = "Requires an authorized Fire TV on the local network"]
    async fn discover_and_connect_to_authorized_fire_tv() {
        let devices = super::discover_fire_tv().await.expect("Discovery failed");
        assert!(!devices.is_empty(), "No authorized Fire TV found");
        for address in devices {
            let status = super::connect_fire_tv(address.parse().unwrap()).await.expect("Connection failed");
            assert!(status.starts_with("Connected to AFT"), "{status}");
            println!("{status}");
        }
    }
}

fn adb(args: &[&str]) -> Result<String, String> {
    let bundled = std::env::var_os("LOCALAPPDATA")
        .map(|path| std::path::PathBuf::from(path).join("Android/Sdk/platform-tools/adb.exe"))
        .filter(|path| path.is_file());
    let mut command = std::process::Command::new(bundled.unwrap_or_else(|| "adb".into()));
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output()
        .map_err(|e| format!("Could not run Android Platform Tools: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("ADB: {stdout} {}", stderr.trim())
        .trim()
        .to_string())
}

#[tauri::command]
pub async fn install_fire_tv_projectivy(
    target: Ipv4Addr,
    apk: std::path::PathBuf,
) -> Result<String, String> {
    if !target.is_private()
        || !apk.is_absolute()
        || !apk.is_file()
        || !apk
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
    {
        return Err("Select an APK file and a local Fire TV address.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let serial = format!("{target}:5555");
        let manufacturer = adb(&["-s", &serial, "shell", "getprop", "ro.product.manufacturer"])?;
        if !manufacturer.eq_ignore_ascii_case("amazon") {
            return Err("Connect to an Amazon Fire TV first.".into());
        }
        let path = apk.to_str().ok_or("The APK path could not be read.")?;
        let result = adb(&["-s", &serial, "install", "-r", path])?;
        if !result.lines().any(|line| line.trim() == "Success") {
            return Err(format!("ADB did not confirm installation: {result}"));
        }
        let packages = adb(&["-s", &serial, "shell", "pm", "list", "packages", "com.spocky.projengmenu"])?;
        if !packages.lines().any(|line| line == "package:com.spocky.projengmenu") {
            return Err("The selected APK installed, but Projectivy Launcher was not found. Check the APK you selected.".into());
        }
        Ok(format!("APK installed on {target}. Projectivy Launcher is present in Your Apps & Channels."))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn connect_fire_tv(target: Ipv4Addr) -> Result<String, String> {
    if !target.is_private() {
        return Err("Enter the Fire TV’s local IPv4 address.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let serial = format!("{target}:5555");
        let connection = adb(&["connect", &serial])?;
        if adb(&["-s", &serial, "get-state"]).as_deref() != Ok("device") {
            return Err(format!("{connection}. Turn on ADB Debugging, approve the laptop on the TV, then click Connect again."));
        }
        let manufacturer = adb(&["-s", &serial, "shell", "getprop", "ro.product.manufacturer"])?;
        if !manufacturer.eq_ignore_ascii_case("amazon") {
            return Err("ADB connected, but this device did not identify itself as an Amazon device.".into());
        }
        let model = adb(&["-s", &serial, "shell", "getprop", "ro.product.model"])?;
        let projectivy = adb(&["-s", &serial, "shell", "pm", "list", "packages", "com.spocky.projengmenu"])?;
        let status = if projectivy.lines().any(|line| line == "package:com.spocky.projengmenu") {
            "Projectivy Launcher is installed."
        } else {
            "Projectivy Launcher was not found."
        };
        Ok(format!("Connected to {model} at {target}. {status}"))
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn discover_fire_tv() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        use std::{collections::BTreeSet, io::ErrorKind, time::{Duration, Instant}};
        let mut devices = BTreeSet::new();
        if let Ok(connected) = adb(&["devices"]) {
            for line in connected.lines().skip(1) {
                let mut fields = line.split_whitespace();
                let Some(serial) = fields.next() else { continue };
                if fields.next() != Some("device") { continue; }
                let Ok(address) = serial.parse::<std::net::SocketAddrV4>() else { continue };
                if !address.ip().is_private() { continue; }
                let manufacturer = adb(&["-s", serial, "shell", "getprop", "ro.product.manufacturer"]);
                let model = adb(&["-s", serial, "shell", "getprop", "ro.product.model"]);
                if manufacturer.is_ok_and(|value| value.eq_ignore_ascii_case("amazon"))
                    && model.is_ok_and(|value| value.starts_with("AFT"))
                {
                    devices.insert(address.ip().to_string());
                }
            }
        }
        if !devices.is_empty() {
            return Ok(devices.into_iter().collect());
        }
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
        socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(|e| e.to_string())?;
        for service in ["urn:dial-multiscreen-org:service:dial:1", "ssdp:all"] {
            let query = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {service}\r\n\r\n");
            socket.send_to(query.as_bytes(), "239.255.255.250:1900").map_err(|e| e.to_string())?;
        }
        let until = Instant::now() + Duration::from_secs(3);
        let mut buffer = [0; 4096];
        while Instant::now() < until {
            match socket.recv_from(&mut buffer) {
                Ok((len, std::net::SocketAddr::V4(peer))) => {
                    let response = String::from_utf8_lossy(&buffer[..len]).to_ascii_lowercase();
                    if peer.ip().is_private() && response.starts_with("http/1.1 200")
                        && ["fire tv", "firetv", "fire-tv", "amazonfire"].iter().any(|name| response.contains(name))
                    {
                        devices.insert(peer.ip().to_string());
                    }
                }
                Ok(_) => {}
                Err(error) if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(devices.into_iter().collect())
    }).await.map_err(|e| e.to_string())?
}
