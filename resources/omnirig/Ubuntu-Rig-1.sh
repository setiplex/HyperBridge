#!/usr/bin/env bash
set -euo pipefail

TARGET_USER="${1:-${SUDO_USER:-}}"
if [[ -z "$TARGET_USER" || "$TARGET_USER" == "root" ]]; then
  echo "Ubuntu Rig 1 requires the normal Ubuntu desktop username." >&2
  exit 1
fi
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6)"
if [[ -z "$TARGET_HOME" ]]; then
  echo "Could not locate the home folder for $TARGET_USER." >&2
  exit 1
fi

export DEBIAN_FRONTEND=noninteractive
echo "[1/8] Installing Ubuntu development prerequisites..."
apt-get update
apt-get install -y ca-certificates curl wget gpg apt-transport-https git python3 python3-pip python3-venv build-essential openssh-server docker.io pciutils
systemctl enable --now ssh docker
usermod -aG docker "$TARGET_USER"
curl -fsSL https://deb.nodesource.com/setup_lts.x | bash -
apt-get install -y nodejs

echo "[2/8] Installing the official Visual Studio Code package..."
install -d -m 0755 /usr/share/keyrings
if [[ ! -f /usr/share/keyrings/microsoft.gpg ]]; then
  wget -qO- https://packages.microsoft.com/keys/microsoft.asc | gpg --dearmor -o /usr/share/keyrings/microsoft.gpg
  chmod 0644 /usr/share/keyrings/microsoft.gpg
fi
cat >/etc/apt/sources.list.d/vscode.sources <<'EOF'
Types: deb
URIs: https://packages.microsoft.com/repos/code
Suites: stable
Components: main
Architectures: amd64 arm64 armhf
Signed-By: /usr/share/keyrings/microsoft.gpg
EOF
apt-get update
apt-get install -y code
install -d -o "$TARGET_USER" -g "$TARGET_USER" "$TARGET_HOME/Desktop"
cp /usr/share/applications/code.desktop "$TARGET_HOME/Desktop/Visual Studio Code.desktop"
chown "$TARGET_USER:$TARGET_USER" "$TARGET_HOME/Desktop/Visual Studio Code.desktop"
chmod +x "$TARGET_HOME/Desktop/Visual Studio Code.desktop"
runuser -u "$TARGET_USER" -- gio set "$TARGET_HOME/Desktop/Visual Studio Code.desktop" metadata::trusted true 2>/dev/null || true

echo "[3/8] Installing Cline and full IDE extensions..."
runuser -u "$TARGET_USER" -- code --install-extension saoudrizwan.claude-dev --force
runuser -u "$TARGET_USER" -- code --install-extension ms-azuretools.vscode-docker --force
runuser -u "$TARGET_USER" -- code --install-extension ms-vscode-remote.remote-containers --force
runuser -u "$TARGET_USER" -- code --install-extension ms-python.python --force
[[ -f /tmp/omnirig/cline-autostart-1.0.0.vsix ]] && runuser -u "$TARGET_USER" -- code --install-extension /tmp/omnirig/cline-autostart-1.0.0.vsix --force
[[ -f /tmp/omnirig/cline-steer-1.0.0.vsix ]] && runuser -u "$TARGET_USER" -- code --install-extension /tmp/omnirig/cline-steer-1.0.0.vsix --force

echo "[4/8] Installing Ollama as a native Linux service..."
if ! command -v ollama >/dev/null 2>&1; then
  curl -fsSL https://ollama.com/install.sh | sh
fi
install -d -m 0755 /etc/systemd/system/ollama.service.d
cat >/etc/systemd/system/ollama.service.d/omnirig.conf <<'EOF'
[Service]
Environment="OLLAMA_KEEP_ALIVE=-1"
Environment="OLLAMA_CONTEXT_LENGTH=32768"
EOF
systemctl daemon-reload
systemctl enable --now ollama

echo "[5/8] Checking NVIDIA GPU support..."
GPU_NOTE="No NVIDIA GPU detected; Ollama will use the available CPU or supported accelerator."
if lspci | grep -qi nvidia; then
  if ! command -v nvidia-smi >/dev/null 2>&1; then
    apt-get install -y ubuntu-drivers-common
    ubuntu-drivers install || true
    GPU_NOTE="NVIDIA hardware detected and the recommended driver was installed; reboot Ubuntu before the first GPU run."
  else
    GPU_NOTE="NVIDIA GPU and driver detected."
  fi
fi

echo "[6/8] Pulling GPT-OSS 20B..."
for _ in $(seq 1 45); do curl -fsS http://127.0.0.1:11434/api/version >/dev/null 2>&1 && break; sleep 1; done
MODEL_READY=false
for attempt in $(seq 1 8); do
  echo "GPT-OSS download attempt $attempt of 8..."
  if ollama pull gpt-oss:20b && ollama list | awk 'NR>1 {print $1}' | grep -qx 'gpt-oss:20b'; then
    MODEL_READY=true
    break
  fi
  echo "The model download stopped before verification. Restarting Ollama and retrying in 15 seconds..." >&2
  systemctl restart ollama
  sleep 15
done
if [[ "$MODEL_READY" != true ]]; then
  echo "GPT-OSS 20B did not finish after 8 automatic attempts." >&2
  exit 1
fi

echo "[7/8] Configuring VS Code and the coding workspace..."
install -d -o "$TARGET_USER" -g "$TARGET_USER" "$TARGET_HOME/Documents" "$TARGET_HOME/.config/Code/User"
cat >"$TARGET_HOME/.config/Code/User/settings.json" <<'EOF'
{
  "workbench.colorTheme": "Default Dark Modern",
  "security.workspace.trust.enabled": false,
  "extensions.autoUpdate": true,
  "terminal.integrated.defaultProfile.linux": "bash"
}
EOF
install -d -o "$TARGET_USER" -g "$TARGET_USER" "$TARGET_HOME/Documents/.vscode" "$TARGET_HOME/.cline/data/settings"
cat >"$TARGET_HOME/Documents/.vscode/settings.json" <<'EOF'
{"files.autoSave":"afterDelay","terminal.integrated.defaultProfile.linux":"bash","git.autofetch":true}
EOF
cat >"$TARGET_HOME/Documents/.clinerules" <<'EOF'
# Communication and execution style

For every meaningful coding or file task, begin with a clear breakdown using these headings: Goal, Approach, Steps, and Verification. Then proceed without asking permission unless a genuinely necessary decision or destructive action requires clarification. Give concise progress updates and finish with the changes, tests, and limitations.
EOF
cat >"$TARGET_HOME/.cline/data/settings/providers.json" <<'EOF'
{"version":1,"lastUsedProvider":"ollama","modes":{},"providers":{"ollama":{"settings":{"provider":"ollama","model":"gpt-oss:20b","baseUrl":"http://127.0.0.1:11434","contextWindow":32768},"tokenSource":"manual"}}}
EOF
cat >"$TARGET_HOME/.cline/data/settings/models.json" <<'EOF'
{"version":1,"providers":{"ollama":{"models":{"gpt-oss:20b":{"name":"GPT-OSS 20B","description":"Direct local Ollama model","contextWindow":32768,"maxTokens":8192,"capabilities":["tools","streaming","reasoning"]}}}}}
EOF
cat >"$TARGET_HOME/.cline/data/globalState.json" <<'EOF'
{"welcomeViewCompleted":true,"isNewUser":false,"mode":"act","planModeApiProvider":"ollama","actModeApiProvider":"ollama","planActSeparateModelsSetting":false,"planModeApiModelId":"gpt-oss:20b","actModeApiModelId":"gpt-oss:20b","planModeOllamaModelId":"gpt-oss:20b","actModeOllamaModelId":"gpt-oss:20b","ollamaModelId":"gpt-oss:20b","ollamaBaseUrl":"http://127.0.0.1:11434","ollamaApiOptionsCtxNum":"32768","requestTimeoutMs":600000}
EOF
chown -R "$TARGET_USER:$TARGET_USER" "$TARGET_HOME/.config/Code" "$TARGET_HOME/Documents"
chown -R "$TARGET_USER:$TARGET_USER" "$TARGET_HOME/.cline"

echo "[8/8] Verifying Ubuntu Rig 1..."
code --version | head -n 1
ollama list
git --version
node --version
python3 --version
docker --version
echo "$GPU_NOTE"
echo "Ubuntu Rig 1 is installed for $TARGET_USER. Sign out and back in once to activate Docker group membership."
