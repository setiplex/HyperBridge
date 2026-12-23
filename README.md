# HyperBridge

A Windows desktop application built with Tauri 2, Rust, and JavaScript for managing XCP-ng virtual machines, remote computers, deployment rigs, network installation, and Fire TV devices.

## Features

- XCP-ng connections, VM setup, power controls, telemetry, and remote display.
- USB controller passthrough and physical-port mapping.
- OmniRig installers for AI and development workloads.
- UEFI iPXE preparation and serving for WorkBench Ubuntu deployments.
- Fire TV discovery, authorized ADB connections, and Projectivy settings controls.
- An Eric's TV preset with YouTube, Netflix, Hulu, Discovery+, and Disney+.

## Development

On Windows, install Node.js/npm, stable Rust, the Microsoft C++ build tools, and the WebView2 runtime required by Tauri.

```powershell
npm ci
npm run tauri dev
```

Validate the frontend and Rust source:

```powershell
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
```

This repository contains source code, not prebuilt HyperBridge installers.

## Configure your devices

Enter your own server and guest addresses and credentials. Addresses using `192.0.2.x` are documentation examples; replace them with your network settings. Installer paths use `C:/HyperBridge` as an example.

OmniRig uses your own authorized SSH identity. Set `HYPERBRIDGE_SSH_KEY` to a private key file on your computer, or use your existing `%USERPROFILE%/.ssh/computer_bridge_ed25519`. Authorize only its public key on your guests. Never commit private keys.

Linux Bridge setup requires `HYPERBRIDGE_SSH_PUBLIC_KEY` containing your public key. The public PXE template does not contain a shared password: set `HYPERBRIDGE_INSTALL_PASSWORD_HASH` in the environment running `resources/workbench-pxe.sh`, or configure the generated installer identity locally before deployment. Without a configured hash, the template's password login is locked. Review the template's disk-selection rules before unattended installation; this workflow can erase the selected disk.

Fire TV requires Android Platform Tools (`adb`), ADB debugging enabled on the Fire TV, and authorization of this computer. Install Projectivy separately. Settings controls change the device itself; applying the Eric's TV preset can replace manually configured app order and zoom.

## Optional assets

Private credentials, screenshots, device exports, installer output, operating-system images, and WorkBench source archives are not published.

Some functions require locally supplied assets:

- `resources/bridges/pc/PC Bridge 1.0.7.exe` for exporting PC Bridge.
- `resources/driver/r8125-module-9.018.00-1.xcpng8.3.x86_64.rpm` and `r8126-module-10.018.00-1.xcpng8.3.x86_64.rpm` for the offline driver operation.
- `resources/omnirig/cline-autostart-1.0.0.vsix` and `cline-steer-1.0.0.vsix` for installers that use those extensions.
- Your Ubuntu ISO, iPXE EFI loader, and WorkBench source archive for PXE deployment.

The source builds without the optional PC Bridge and driver binaries. Those operations report missing assets until supplied. This initial snapshot has been checked with a frontend build, Rust compilation checks, and secret scanning; hardware-dependent workflows have not all been retested from a fresh clone.

## Licensing

No project-wide open-source license has been selected yet. Public availability does not grant a general license to redistribute or modify this project's code. Third-party components and trademarks remain subject to their respective licenses and owners.
