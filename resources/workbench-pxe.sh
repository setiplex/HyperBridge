#!/usr/bin/env bash
set -euo pipefail

# Run in a new directory on the PXE host. Serve this directory over HTTP(S).
if [[ $# != 3 ]]; then
  echo "Usage: bash workbench-pxe.sh BASE_URL UBUNTU_SERVER_ISO WORKBENCH_SOURCE_TAR_GZ" >&2
  exit 2
fi
base=${1%/}
iso=$2
source_archive=$3
[[ $base =~ ^https?://[A-Za-z0-9.:-]+(/[A-Za-z0-9._/-]+)*$ ]]
[[ -f $iso && -f $source_archive ]]
for file in ubuntu.iso workbench.tar.gz boot.ipxe vmlinuz initrd user-data meta-data autoinstall.yaml install-config-hook; do
  if [[ -e $file ]]; then echo "Use an empty output directory: $file already exists." >&2; exit 1; fi
done
tar -tzf "$source_archive" | awk '$0 == "tools/setup-linux-kiosk.sh" || $0 == "./tools/setup-linux-kiosk.sh" { found=1 } END { exit !found }'
mount_dir=$(mktemp -d)
sudo mount -o loop,ro -- "$iso" "$mount_dir"
trap 'sudo umount "$mount_dir" && rmdir "$mount_dir"' EXIT
cp "$mount_dir/casper/vmlinuz" "$mount_dir/casper/initrd" .
cp -- "$iso" ubuntu.iso
cp -- "$source_archive" workbench.tar.gz
digest=$(sha256sum workbench.tar.gz | cut -d' ' -f1)
cat > boot.ipxe <<EOF
#!ipxe
kernel $base/vmlinuz initrd=initrd.magic ip=dhcp iso-url=$base/ubuntu.iso cloud-config-url=$base/user-data autoinstall subiquity.autoinstallpath=autoinstall.yaml --- || exit
initrd $base/initrd
initrd $base/autoinstall.yaml /workbench-autoinstall.yaml || exit
initrd $base/install-config-hook /scripts/init-bottom/99workbenchconfig mode=755 mkdir=1 || exit
boot
EOF
cat > install-config-hook <<EOF
#!/bin/sh
case "\$1" in prereqs) exit 0 ;; esac
if ! cp /workbench-autoinstall.yaml "\${rootmnt:-/root}/autoinstall.yaml"; then
    echo "WorkBench: failed to stage unattended configuration" >&2
    exit 1
fi
EOF
cat > meta-data <<EOF
instance-id: workbench-optiplex
EOF
cat > user-data <<EOF
#cloud-config
autoinstall:
  version: 1
  interactive-sections: []
  early-commands:
    - python3 -c 'import urllib.request; urllib.request.urlopen("$base/status/autoinstall-started", timeout=5).close()' || true
    - |
      python3 - <<'PY'
      import json
      import subprocess
      import yaml

      subprocess.run(["udevadm", "settle"], check=True)
      inventory = json.loads(subprocess.check_output(
          ["lsblk", "--json", "--bytes", "--nodeps", "--output", "PATH,TYPE,TRAN,SIZE"]
      ))
      candidates = [
          disk["path"] for disk in inventory["blockdevices"]
          if disk["type"] == "disk"
          and disk["tran"] == "nvme"
          and disk["path"].startswith("/dev/nvme")
          and 250_000_000_000 <= int(disk["size"]) <= 260_000_000_000
      ]
      if len(candidates) != 1:
          raise SystemExit(f"Expected exactly one 256 GB NVMe disk; found {len(candidates)}. No disk selected.")

      path = "/autoinstall.yaml"
      with open(path, encoding="utf-8") as stream:
          config = yaml.safe_load(stream)
      settings = config.get("autoinstall", config)
      settings["storage"]["layout"]["match"] = {"path": candidates[0]}
      with open(path, "w", encoding="utf-8") as stream:
          yaml.safe_dump(config, stream, sort_keys=False)
      PY
    - python3 -c 'import urllib.request; urllib.request.urlopen("$base/status/nvme-selected", timeout=5).close()' || true
    - curl --fail --noproxy '*' --connect-timeout 8 --max-time 180 --retry 2 --retry-max-time 200 --output /run/workbench-source.tar.gz $base/workbench.tar.gz
    - echo '$digest  /run/workbench-source.tar.gz' | sha256sum --check
  identity:
    # WorkBench password encoding revision 2
    realname: WorkBench Administrator
    hostname: workbench
    username: wbadmin
    password: '${HYPERBRIDGE_INSTALL_PASSWORD_HASH:-!}'
  locale: en_US.UTF-8
  network:
    version: 2
    ethernets:
      enp1s0:
        dhcp4: true
        dhcp6: false
        accept-ra: false
        link-local: []
        optional: true
  ssh:
    install-server: true
    allow-pw: true
  keyboard:
    layout: us
  source:
    id: ubuntu-server
  apt:
    geoip: false
    fallback: offline-install
    mirror-selection:
      primary:
        - arches: [amd64]
          uri: https://archive.ubuntu.com/ubuntu/
  storage:
    layout:
      name: direct
      ptable: gpt
      match:
        path: /dev/workbench-unverified-nvme
  packages: [curl, sudo]
  error-commands:
    - python3 -c 'import urllib.request; urllib.request.urlopen("$base/status/installer-failed", timeout=5).close()' || true
  late-commands:
    - python3 -c 'import urllib.request; urllib.request.urlopen("$base/status/install-late-stage", timeout=5).close()' || true
    - cp /run/workbench-source.tar.gz /target/var/tmp/workbench.tar.gz
    - curtin in-target -- mkdir -p /opt/workbench-source
    - curtin in-target -- tar --no-same-owner -xzf /var/tmp/workbench.tar.gz -C /opt/workbench-source
    - |
      curtin in-target -- python3 - <<'PY'
      from pathlib import Path
      source = Path("/opt/workbench-source/src-tauri/src/main.rs")
      text = source.read_text(encoding="utf-8")
      start = text.index("fn default_config() -> DesktopConfig {")
      before, defaults = text[:start], text[start:]
      assignment = "            module_layout: String::new(),"
      if assignment not in defaults:
          raise SystemExit("WorkBench administrator layout could not be assigned.")
      defaults = defaults.replace(assignment, '            module_layout: "Default - Administrator.json".to_string(),', 1)
      source.write_text(before + defaults, encoding="utf-8")
      PY
    - |
      mkdir -p /target/etc/systemd/system/lightdm.service.d /target/usr/local/bin
      cat > /target/usr/local/bin/workbench-display <<'DISPLAY_SCRIPT'
      #!/usr/bin/python3
      import os
      import socket
      import subprocess
      import threading
      
      relay, vnc = socket.socketpair()
      with relay, vnc, subprocess.Popen([
          "/usr/bin/x11vnc", "-inetd", "-display", ":0", "-auth",
          "/home/workbench-kiosk/.Xauthority", "-viewonly", "-nopw", "-quiet",
      ], stdin=vnc, stdout=vnc, stderr=subprocess.DEVNULL) as child:
          vnc.close()
      
          def forward_input():
              try:
                  while data := os.read(0, 65536):
                      relay.sendall(data)
                  relay.shutdown(socket.SHUT_WR)
              except OSError:
                  pass
      
          threading.Thread(target=forward_input, daemon=True).start()
          try:
              while data := relay.recv(65536):
                  view = memoryview(data)
                  while view:
                      view = view[os.write(1, view):]
          finally:
              if child.poll() is None:
                  child.terminate()
      DISPLAY_SCRIPT
      chmod 0755 /target/usr/local/bin/workbench-display
      printf '%s\n' 'wbadmin ALL=(workbench-kiosk) NOPASSWD: /usr/local/bin/workbench-display ""' > /target/etc/sudoers.d/90-workbench-display
      chmod 0440 /target/etc/sudoers.d/90-workbench-display
      cat > /target/etc/systemd/system/lightdm.service.d/90-workbench-ready.conf <<'UNIT'
      [Unit]
      ConditionPathExists=/var/lib/workbench-kiosk-ready
      UNIT
      cat > /target/etc/systemd/system/workbench-first-boot.service <<'UNIT'
      [Unit]
      Description=Build and configure WorkBench kiosk
      Wants=network-online.target
      After=network-online.target
      ConditionPathExists=!/var/lib/workbench-kiosk-ready

      [Service]
      Type=oneshot
      Environment=DEBIAN_FRONTEND=noninteractive
      Environment=NEEDRESTART_MODE=l
      Environment=CARGO_BUILD_JOBS=2
      ExecStart=/usr/bin/bash /opt/workbench-source/tools/setup-linux-kiosk.sh --provision
      ExecStartPost=-/usr/bin/apt-get install -y x11vnc
      ExecStartPost=/usr/bin/test -x /usr/bin/workbench
      ExecStartPost=/usr/bin/systemctl is-enabled lightdm.service
      ExecStartPost=/usr/bin/test -s /etc/lightdm/lightdm.conf.d/90-workbench-kiosk.conf
      ExecStartPost=/usr/sbin/usermod -aG render workbench-kiosk
      ExecStartPost=/usr/sbin/runuser -u workbench-kiosk -- /usr/bin/mkdir -p /home/workbench-kiosk/WorkBench
      ExecStartPost=/usr/sbin/runuser -u workbench-kiosk -- /usr/bin/cp -rn /opt/workbench-source/Modules /home/workbench-kiosk/WorkBench/
      ExecStartPost=/usr/sbin/runuser -u workbench-kiosk -- /usr/bin/cp -n /opt/workbench-source/package.json /home/workbench-kiosk/WorkBench/
      ExecStartPost=/usr/bin/sed -i '2a export WORKBENCH_ROOT=/home/workbench-kiosk/WorkBench' /usr/local/bin/workbench-kiosk-session
      ExecStartPost=/usr/bin/touch /var/lib/workbench-kiosk-ready
      ExecStartPost=/usr/bin/systemctl --no-block start lightdm.service
      ExecStartPost=-/bin/sh -c 'test -x /usr/bin/x11vnc && tr -d : </sys/class/net/enp1s0/address | xargs -I MAC /usr/bin/curl --fail --noproxy "*" --max-time 5 "$base/status/workbench-ready/MAC"'
      StandardOutput=append:/var/log/workbench-kiosk-install.log
      StandardError=inherit
      TimeoutStartSec=2h

      [Install]
      WantedBy=multi-user.target
      UNIT
      systemctl --root=/target enable workbench-first-boot.service
EOF
tail -n +2 user-data > autoinstall.yaml
printf 'write_files:\n  - path: /autoinstall.yaml\n    permissions: "0600"\n    content: |\n' >> user-data
sed 's/^/      /' autoinstall.yaml >> user-data
echo "Serve this directory at $base and chain $base/boot.ipxe from your UEFI iPXE server."
echo "At Ubuntu storage, select the 256 GB SSD by model and confirm EFI is on the SSD."
