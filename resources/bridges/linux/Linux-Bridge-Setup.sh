#!/usr/bin/env bash
set -Eeuo pipefail

readonly LINUX_BRIDGE_KEY="${HYPERBRIDGE_SSH_PUBLIC_KEY:?Set HYPERBRIDGE_SSH_PUBLIC_KEY to your own SSH public key before running setup.}"

on_error() {
  local exit_code=$?
  printf '\nLinux Bridge setup failed near line %s.\n' "${BASH_LINENO[0]:-unknown}" >&2
  printf 'Copy the error shown above before closing this window.\n' >&2
  exit "$exit_code"
}
trap on_error ERR

if [[ "$(uname -s)" != "Linux" ]]; then
  echo 'Linux Bridge must be run inside the Ubuntu machine.' >&2
  exit 1
fi

target_user="${SUDO_USER:-${USER:-}}"
if [[ -z "$target_user" || "$target_user" == 'root' ]]; then
  target_user="$(logname 2>/dev/null || true)"
fi
if [[ -z "$target_user" || "$target_user" == 'root' ]] || ! id "$target_user" >/dev/null 2>&1; then
  echo 'Run this while signed into the normal Ubuntu desktop account.' >&2
  exit 1
fi

target_home="$(getent passwd "$target_user" | cut -d: -f6)"
if [[ -z "$target_home" || ! -d "$target_home" ]]; then
  echo "Could not locate the home folder for $target_user." >&2
  exit 1
fi

echo 'Linux Bridge — OmniRig connection setup'
echo "Ubuntu account: $target_user"
echo
sudo -v

echo '[1/6] Installing OpenSSH Server...'
sudo env DEBIAN_FRONTEND=noninteractive apt-get update
sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y openssh-server

echo '[2/6] Installing the OmniRig connection key...'
sudo install -d -m 700 -o "$target_user" -g "$target_user" "$target_home/.ssh"
sudo touch "$target_home/.ssh/authorized_keys"
if ! sudo grep -Fqx "$LINUX_BRIDGE_KEY" "$target_home/.ssh/authorized_keys"; then
  printf '%s\n' "$LINUX_BRIDGE_KEY" | sudo tee -a "$target_home/.ssh/authorized_keys" >/dev/null
fi
sudo chown "$target_user:$target_user" "$target_home/.ssh/authorized_keys"
sudo chmod 600 "$target_home/.ssh/authorized_keys"

echo '[3/6] Configuring SSH access...'
sudo install -d -m 755 /etc/ssh/sshd_config.d
sudo tee /etc/ssh/sshd_config.d/00-linux-bridge.conf >/dev/null <<'EOF'
# Managed by Linux Bridge for OmniRig.
PubkeyAuthentication yes
PasswordAuthentication yes
KbdInteractiveAuthentication yes
UsePAM yes
EOF
sudo sshd -t

echo '[4/6] Starting SSH automatically...'
sudo systemctl unmask ssh.service >/dev/null 2>&1 || true
sudo systemctl enable --now ssh
sudo systemctl restart ssh

echo '[5/6] Opening the Ubuntu firewall...'
if command -v ufw >/dev/null 2>&1; then
  sudo ufw allow OpenSSH >/dev/null
fi

echo '[6/6] Verifying Linux Bridge...'
sudo systemctl is-active --quiet ssh
if ! ss -ltn | awk '$4 ~ /:22$/ { found=1 } END { exit !found }'; then
  echo 'OpenSSH is running but port 22 is not listening.' >&2
  exit 1
fi

mapfile -t lan_addresses < <(hostname -I | tr ' ' '\n' | awk '/^[0-9]+\./ && $0 !~ /^127\./ && $0 !~ /^169\.254\./')
primary_address="${lan_addresses[0]:-}"

echo
echo '============================================================'
echo ' Linux Bridge is ready for OmniRig'
echo '============================================================'
echo " Username: $target_user"
echo ' Port:     22'
if [[ -n "$primary_address" ]]; then
  echo " Address:  $primary_address"
else
  echo ' Address:  Run: hostname -I'
fi
echo
echo 'In OmniRig, right-click this Ubuntu VM and save the values above.'
echo 'The password field may be left blank because the OmniRig key is installed.'

