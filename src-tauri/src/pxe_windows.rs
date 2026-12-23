use std::{
    fs::File,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, UdpSocket},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

pub struct Server(
    Arc<AtomicBool>,
    Vec<thread::JoinHandle<()>>,
    Arc<std::sync::Mutex<&'static str>>,
);
static DISCOVERED: std::sync::Mutex<Option<([u8; 6], std::time::Instant)>> =
    std::sync::Mutex::new(None);
static WORKBENCH_READY: std::sync::Mutex<Option<(String, Ipv4Addr)>> = std::sync::Mutex::new(None);

pub fn workbench_ready(mac: &str) -> Option<Ipv4Addr> {
    let ready = WORKBENCH_READY.lock().ok()?;
    ready.as_ref().filter(|(target, _)| target == mac).map(|(_, address)| *address)
}

pub fn recent_client(since: std::time::Instant) -> Option<String> {
    let (mac, seen) = (*DISCOVERED.lock().ok()?)?;
    (seen >= since).then(|| {
        mac.iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(":")
    })
}
impl Server {
    pub fn progress(&self) -> &'static str {
        self.2.lock().map(|value| *value).unwrap_or("")
    }
}

fn log_event(message: &str) {
    if let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(std::env::temp_dir().join("hyperbridge-pxe.log"))
    {
        let _ = writeln!(log, "{:?} {message}", std::time::SystemTime::now());
    }
}

fn report(progress: &std::sync::Mutex<&'static str>, message: &'static str) {
    if let Ok(mut value) = progress.lock() {
        if *value == message {
            return;
        }
        *value = message;
        log_event(message);
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        for worker in self.1.drain(..) {
            let _ = worker.join();
        }
    }
}

const FILES: &[&str] = &[
    "boot.ipxe",
    "autoinstall.yaml",
    "install-config-hook",
    "vmlinuz",
    "initrd",
    "ubuntu.iso",
    "meta-data",
    "user-data",
    "workbench.tar.gz",
];

#[cfg(windows)]
fn pin_reply_socket(socket: &UdpSocket, ip: Ipv4Addr) -> io::Result<(u32, u32)> {
    use std::os::windows::{io::AsRawSocket, process::CommandExt};
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!(
            "Get-NetIPAddress -AddressFamily IPv4 -IPAddress '{ip}' -ErrorAction Stop | ForEach-Object {{ '{{0}} {{1}}' -f $_.InterfaceIndex, $_.PrefixLength }}"
        )])
        .creation_flags(0x08000000)
        .output()?;
    let values = String::from_utf8_lossy(&output.stdout);
    let fields: Vec<_> = values.split_whitespace().collect();
    let [index, prefix] = fields.as_slice() else {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            format!("Expected one Windows adapter with address {ip}"),
        ));
    };
    let index: u32 = index.parse().map_err(io::Error::other)?;
    let prefix: u32 = prefix.parse().map_err(io::Error::other)?;
    if !output.status.success() || index == 0 || prefix > 32 {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "Invalid Windows adapter configuration",
        ));
    }
    #[link(name = "Ws2_32")]
    extern "system" {
        fn setsockopt(socket: usize, level: i32, option: i32, value: *const u8, length: i32)
            -> i32;
        fn WSAGetLastError() -> i32;
    }
    let bytes = index.to_be_bytes();
    // IPPROTO_IP / IP_UNICAST_IF expects the index in network byte order.
    if unsafe { setsockopt(socket.as_raw_socket() as usize, 0, 31, bytes.as_ptr(), 4) } != 0 {
        return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
    }
    Ok((index, prefix))
}

pub fn start(
    ip: Ipv4Addr,
    mac: [u8; 6],
    directory: PathBuf,
    loader: PathBuf,
) -> io::Result<Server> {
    for name in FILES {
        File::open(directory.join(name))?;
    }
    let image = Arc::new(std::fs::read(loader)?);
    if !image.starts_with(b"MZ") || image.len() >= 512 * 65535 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid EFI boot loader",
        ));
    }
    let udp = |address, port| {
        let socket = UdpSocket::bind((address, port))
            .map_err(|e| io::Error::new(e.kind(), format!("UDP {port}: {e}")))?;
        socket.set_nonblocking(true)?;
        Ok::<_, io::Error>(socket)
    };
    let dhcp = udp(Ipv4Addr::UNSPECIFIED, 67)?;
    dhcp.set_broadcast(true)?;
    let proxy = udp(ip, 4011)?;
    let wifi = ip == Ipv4Addr::new(192, 168, 12, 216);
    #[cfg(windows)]
    let (index, prefix) = if wifi {
        pin_reply_socket(&dhcp, ip)?
    } else {
        (0, 0)
    };
    #[cfg(not(windows))]
    let (index, prefix) = (0, 0);
    let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
    let broadcast = if prefix < 31 {
        Ipv4Addr::from(u32::from(ip) | !mask)
    } else {
        Ipv4Addr::BROADCAST
    };
    let tftp = udp(ip, 69)?;
    let http = TcpListener::bind((ip, 8080))?;
    http.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let running = stop.clone();
    let progress = Arc::new(std::sync::Mutex::new(""));
    let network_progress = progress.clone();
    let network = thread::spawn(move || {
        let url = format!("http://{ip}:8080/boot.ipxe");
        let autoexec = Arc::new(format!("#!ipxe\ndhcp\nchain {url}\n").into_bytes());
        let mut packet = [0; 2048];
        while !running.load(Ordering::Relaxed) {
            for (socket, discovery_port) in [(&dhcp, true), (&proxy, false)] {
                if let Ok((size, peer)) = socket.recv_from(&mut packet) {
                    if let Some(source) = packet[..size]
                        .get(28..34)
                        .and_then(|bytes| <[u8; 6]>::try_from(bytes).ok())
                    {
                        if source != [0; 6] && reply(&packet[..size], ip, source, &url).is_some() {
                            if let Ok(mut seen) = DISCOVERED.lock() {
                                *seen = Some((source, std::time::Instant::now()));
                            }
                        }
                    }
                    if let Some(reply) = reply(&packet[..size], ip, mac, &url) {
                        report(&network_progress, "OptiPlex detected. Sending PXE reply.");
                        let client = Ipv4Addr::new(packet[12], packet[13], packet[14], packet[15]);
                        let usable = |address: Ipv4Addr| {
                            !address.is_unspecified()
                                && !address.is_loopback()
                                && !address.is_multicast()
                                && address != broadcast
                                && address != Ipv4Addr::BROADCAST
                                && address != ip
                                && (u32::from(address) & mask) == (u32::from(ip) & mask)
                        };
                        let target = if !discovery_port {
                            peer
                        } else if !wifi {
                            if peer.ip().is_unspecified() || packet[10] & 128 != 0 {
                                std::net::SocketAddr::from((Ipv4Addr::BROADCAST, 68))
                            } else {
                                peer
                            }
                        } else if let std::net::IpAddr::V4(source) = peer.ip() {
                            let address = if usable(source) {
                                source
                            } else if usable(client) {
                                client
                            } else {
                                broadcast
                            };
                            std::net::SocketAddr::from((address, 68))
                        } else {
                            std::net::SocketAddr::from((broadcast, 68))
                        };
                        if socket.send_to(&reply, target).is_ok() {
                            let filename = String::from_utf8_lossy(&reply[108..236]);
                            log_event(&format!(
                                "PXE peer {peer}, server {ip}, adapter index {index}, reply to {target}, boot file {}",
                                filename.trim_end_matches('\0')
                            ));
                            report(
                                &network_progress,
                                "OptiPlex detected. PXE reply sent. Waiting for the bootloader request.",
                            );
                        } else {
                            report(
                                &network_progress,
                                "The Dell requested PXE, but Windows could not send the reply.",
                            );
                        }
                    } else if size >= 240 && packet[28..34] == mac {
                        report(
                            &network_progress,
                            "OptiPlex detected. Waiting for a supported UEFI PXE request.",
                        );
                    }
                }
            }
            if let Ok((size, peer)) = tftp.recv_from(&mut packet) {
                let request = &packet[..size];
                let filename = request
                    .strip_prefix(&[0, 1])
                    .and_then(|fields| fields.split(|byte| *byte == 0).next());
                if let Some(name) = filename {
                    log_event(&format!(
                        "TFTP request from {peer}: {:?}",
                        String::from_utf8_lossy(name)
                    ));
                }
                if let Some(image) = filename.and_then(|name| {
                    let name = name.strip_prefix(b"/").unwrap_or(name);
                    if name.eq_ignore_ascii_case(b"snponly.efi") {
                        Some(image.clone())
                    } else if name.eq_ignore_ascii_case(b"autoexec.ipxe") {
                        Some(autoexec.clone())
                    } else {
                        None
                    }
                }) {
                    let bootloader = Arc::ptr_eq(&image, &autoexec) == false;
                    report(
                        &network_progress,
                        if bootloader {
                            "The Dell requested the iPXE bootloader."
                        } else {
                            "iPXE requested its startup script."
                        },
                    );
                    let options = request[2..]
                        .split(|byte| *byte == 0)
                        .skip(2)
                        .map(|field| field.to_vec())
                        .collect::<Vec<_>>();
                    let running = running.clone();
                    let transfer_progress = network_progress.clone();
                    thread::spawn(move || {
                        let Ok(socket) = UdpSocket::bind((ip, 0)) else {
                            return;
                        };
                        if socket.connect(peer).is_err()
                            || socket
                                .set_read_timeout(Some(Duration::from_secs(1)))
                                .is_err()
                        {
                            return;
                        }
                        let mut block_size = 512;
                        let mut offer = vec![0, 6];
                        for pair in options.chunks_exact(2) {
                            let value = std::str::from_utf8(&pair[1])
                                .ok()
                                .and_then(|v| v.parse::<usize>().ok());
                            if pair[0].eq_ignore_ascii_case(b"blksize") {
                                if let Some(size) =
                                    value.filter(|size| (512..=65464).contains(size))
                                {
                                    block_size = size.min(1468);
                                    offer.extend_from_slice(
                                        format!("blksize\0{block_size}\0").as_bytes(),
                                    );
                                }
                            } else if pair[0].eq_ignore_ascii_case(b"tsize") && value == Some(0) {
                                offer.extend_from_slice(
                                    format!("tsize\0{}\0", image.len()).as_bytes(),
                                );
                            }
                        }
                        let send_and_wait = |data: &[u8], block: [u8; 2]| {
                            (0..4).any(|_| {
                                if running.load(Ordering::Relaxed) || socket.send(data).is_err() {
                                    return false;
                                }
                                let mut ack = [0; 516];
                                socket.recv(&mut ack).ok() == Some(4)
                                    && ack[..4] == [0, 4, block[0], block[1]]
                            })
                        };
                        if offer.len() > 2 && !send_and_wait(&offer, [0, 0]) {
                            report(
                                &transfer_progress,
                                "The Dell did not acknowledge TFTP negotiation.",
                            );
                            return;
                        }
                        for (index, chunk) in image
                            .chunks(block_size)
                            .chain((image.len() % block_size == 0).then_some(&[][..]))
                            .enumerate()
                        {
                            let block = ((index + 1) as u16).to_be_bytes();
                            let mut data = vec![0, 3, block[0], block[1]];
                            data.extend(chunk);
                            if !send_and_wait(&data, block) {
                                if !running.load(Ordering::Relaxed) {
                                    log_event(&format!("TFTP timed out waiting for {peer} to acknowledge bootloader block {}", index + 1));
                                    report(&transfer_progress, "The Dell requested the bootloader, but its TFTP transfer timed out.");
                                }
                                return;
                            }
                        }
                        report(
                            &transfer_progress,
                            if bootloader {
                                "The Dell acknowledged the complete iPXE bootloader. Waiting for iPXE to start."
                            } else {
                                "iPXE received its startup script."
                            },
                        );
                    });
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
    });
    let running = stop.clone();
    let http_progress = progress.clone();
    let web = thread::spawn(move || {
        while !running.load(Ordering::Relaxed) {
            if let Ok((mut stream, peer)) = http.accept() {
                let directory = directory.clone();
                let running = running.clone();
                let http_progress = http_progress.clone();
                thread::spawn(move || -> io::Result<()> {
                    use std::io::BufRead;
                    // Windows can inherit the listener's nonblocking mode.
                    // Each transfer has its own thread and socket timeouts.
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
                    let mut request = String::new();
                    {
                        let mut reader = io::BufReader::new(&stream).take(16384);
                        reader.read_line(&mut request)?;
                        let mut header = String::new();
                        loop {
                            header.clear();
                            if reader.read_line(&mut header)? == 0 {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    "Incomplete HTTP headers",
                                ));
                            }
                            if header == "\r\n" || header == "\n" {
                                break;
                            }
                        }
                    }
                    let mut words = request.split_whitespace();
                    let method = words.next().unwrap_or_default();
                    let name = words.next().unwrap_or_default().trim_start_matches('/');
                    if method == "GET" {
                        if let Some(target) = name.strip_prefix("status/workbench-ready/") {
                            let expected = mac.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
                            if target == expected {
                                if let std::net::IpAddr::V4(address) = peer.ip() {
                                    if let Ok(mut ready) = WORKBENCH_READY.lock() {
                                        *ready = Some((expected, address));
                                    }
                                }
                                report(&http_progress, "WorkBench installed.");
                                return stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                            }
                        }
                        let milestone = match name {
                            "status/autoinstall-started" => {
                                Some("Ubuntu started unattended installation.")
                            }
                            "status/nvme-selected" => Some("Ubuntu identified the 256 GB NVMe."),
                            "status/installer-failed" => {
                                Some("Ubuntu reported an installation failure.")
                            }
                            "status/install-late-stage" => {
                                Some("Ubuntu reached the WorkBench setup stage.")
                            }
                            _ => None,
                        };
                        if let Some(message) = milestone {
                            report(&http_progress, message);
                            return stream.write_all(
                                b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                    if !matches!(method, "GET" | "HEAD") || !FILES.contains(&name) {
                        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                    let mut file = File::open(directory.join(name))?;
                    if method == "GET" {
                        match name {
                            "vmlinuz" | "initrd" => {
                                report(&http_progress, "The Dell requested Ubuntu boot files.")
                            }
                            "boot.ipxe" => {
                                report(&http_progress, "The iPXE boot script was requested.")
                            }
                            "ubuntu.iso" => {
                                report(&http_progress, "Serving the Ubuntu installer ISO.")
                            }
                            "user-data" => report(
                                &http_progress,
                                "Ubuntu requested the WorkBench installation configuration.",
                            ),
                            _ => {}
                        }
                    }
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                        file.metadata()?.len(),
                        match name {
                            "user-data" => "text/cloud-config",
                            "meta-data" | "boot.ipxe" => "text/plain",
                            _ => "application/octet-stream",
                        }
                    )?;
                    if method == "GET" {
                        let mut buffer = [0; 65536];
                        while !running.load(Ordering::Relaxed) {
                            let size = file.read(&mut buffer)?;
                            if size == 0 {
                                break;
                            }
                            if let Err(error) = stream.write_all(&buffer[..size]) {
                                log_event(&format!("HTTP transfer of {name} ended early: {error}"));
                                return Err(error);
                            }
                        }
                        if !running.load(Ordering::Relaxed) {
                            log_event(&format!("HTTP transfer of {name} completed"));
                        }
                    }
                    Ok(())
                });
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }
    });
    Ok(Server(stop, vec![network, web], progress))
}

fn reply(request: &[u8], ip: Ipv4Addr, mac: [u8; 6], url: &str) -> Option<Vec<u8>> {
    if request.len() < 240
        || request[..3] != [1, 1, 6]
        || request[28..34] != mac
        || request[236..240] != [99, 130, 83, 99]
    {
        return None;
    }
    let (mut kind, mut pxe, mut ipxe, mut uefi) = (0, false, false, false);
    let mut options = &request[240..];
    while let Some((&code, rest)) = options.split_first() {
        options = rest;
        if code == 255 {
            break;
        }
        if code == 0 {
            continue;
        }
        let (&size, data) = options.split_first()?;
        let value = data.get(..usize::from(size))?;
        options = &data[value.len()..];
        match code {
            53 if size == 1 => kind = value[0],
            60 => {
                pxe = value.starts_with(b"PXEClient");
                uefi |= value.starts_with(b"PXEClient:Arch:00007")
                    || value.starts_with(b"PXEClient:Arch:00009");
            }
            77 => ipxe |= value == b"iPXE" || value == b"\x04iPXE",
            93 => {
                uefi |= value
                    .chunks_exact(2)
                    .any(|arch| matches!(arch, [0, 7] | [0, 9]))
            }
            _ => {}
        }
    }
    if !matches!(kind, 1 | 3) || !(ipxe || (pxe && uefi)) {
        return None;
    }
    let boot = if ipxe { url } else { "snponly.efi" };
    let mut response = request[..240].to_vec();
    response[0] = 2;
    response[16..20].fill(0);
    response[20..24].copy_from_slice(&ip.octets());
    response[24..28].fill(0);
    response[44..236].fill(0);
    response[108..108 + boot.len()].copy_from_slice(boot.as_bytes());
    response.extend([53, 1, if kind == 1 { 2 } else { 5 }, 54, 4]);
    response.extend(ip.octets());
    response.extend([60, 9]);
    response.extend(b"PXEClient");
    // The reply already carries the boot server and filename.
    let server_name = ip.to_string();
    response.extend([43, 4, 6, 1, 0x2b, 255, 66, server_name.len() as u8]);
    response.extend(server_name.as_bytes());
    response.extend([67, boot.len() as u8]);
    response.extend(boot.as_bytes());
    response.push(255);
    response.resize(response.len().max(300), 0);
    Some(response)
}
