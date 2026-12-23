import './styles.css'
import { mountUsbRearMap } from './usb-rear-map.js'
import './usb-listener.css'
import './compact.css'
import './dashboard-charts.css'
import { dashboardMarkup, sampleStats } from './dashboard-charts.js'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open, save } from '@tauri-apps/plugin-dialog'
import { createIcons, Server, Box, Boxes, Settings, HardDrive, Usb, Cpu, MemoryStick, Network, Disc3, ShieldCheck, Rocket, FolderOpen, CheckCircle2, CircleAlert, LoaderCircle, Eye, EyeOff, ChevronDown, MonitorPlay, Cloud, Monitor, MonitorCog, SlidersHorizontal, TriangleAlert, ListTodo, Users, LayoutGrid, Power, RotateCw, Trash2, Radio, RadioTower, Unplug, Square, Bone, CircuitBoard } from 'lucide'
import { siProxmox, siTruenas, siVirtualbox } from 'simple-icons'
import RFB from '@novnc/novnc'
import QRCode from 'qrcode'
import { fireTvMarkup, fireTvRigName, fireTvLayouts, mountFireTvEditor } from './fire-tv.js'

const app = document.querySelector('#app')
const brandSvg = icon => `<svg class="platform-logo brand-vector" viewBox="0 0 24 24" aria-hidden="true"><path fill="#${icon.hex}" d="${icon.path}"/></svg>`

app.innerHTML = `
  <div class="shell">
    <div class="aurora aurora-one"></div><div class="aurora aurora-two"></div>
    <header class="topbar">
      <div class="brand"><img class="brand-mark" src="/hyperbridge-icon-master.png" alt="HyperBridge logo" style="display:block;object-fit:contain;background:transparent;border-radius:0;box-shadow:none" /><div><strong>HyperBridge</strong><span>One console. Every hypervisor.</span></div></div>
       <div class="server-picker" id="serverPicker">
         <span>Server/Computer</span>
         <button type="button" class="server-picker-button" id="serverPickerButton" aria-haspopup="listbox" aria-expanded="false"><img id="selectedPlatformLogo" class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><b id="selectedPlatformName">XCP</b><i data-lucide="chevron-down"></i></button>
         <div class="server-picker-menu hidden" id="serverPickerMenu" role="listbox">
           <button type="button" data-platform="pxe"><i data-lucide="network" class="platform-logo"></i><span>UEFI iPXE Server</span></button>
           <button type="button" data-platform="xcp"><img class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><span>XCP</span></button>
           <button type="button" data-platform="proxmox">${brandSvg(siProxmox)}<span>Proxmox</span></button>
           <button type="button" data-platform="truenas">${brandSvg(siTruenas)}<span>TrueNAS</span></button>
           <button type="button" data-platform="virtualbox">${brandSvg(siVirtualbox)}<span>VirtualBox</span></button>
           <button type="button" data-platform="individual"><svg class="platform-logo" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v4m-4 0h8"/></svg><span>Remote PC</span></button>
           <button type="button" data-platform="fire-tv"><i data-lucide="monitor-play" class="platform-logo"></i><span>Fire TV</span></button>
         </div>
       </div>
       <div class="server-chip" id="serverChip" title="Right-click to enter credentials"><span class="pulse"></span><div><b id="headerStatus">Not connected</b><small id="headerHost">Right-click to connect</small></div></div>
       <div id="quickConnect" class="quick-connect hidden">
         <div class="quick-connect-head"><div><b id="quickConnectTitle">Connect to XCP</b><span>Host administrator credentials</span></div><button type="button" id="closeQuickConnect">×</button></div>
         <label><span>Host</span><input id="quickHost" value="192.0.2.153" /></label>
         <div class="quick-row"><label><span>Username</span><input id="quickUsername" value="root" /></label><label class="quick-port"><span>Port</span><input id="quickPort" type="number" value="22" /></label></div>
         <label><span>Password</span><input id="quickPassword" type="password" autocomplete="current-password" /></label>
         <button type="button" class="btn primary" id="quickConnectButton">Connect</button>
       </div>
    </header>
    <div class="workspace">
      <aside class="sidebar">
        <p class="eyebrow">Workspace</p>
         <button class="nav-item hypervisor-nav" id="navVms"><img id="navPlatformLogo" class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><span id="navPlatformName">XCP</span></button>
         <button type="button" class="nav-item workspace-compact hidden" id="navPxeWorkbench"><i data-lucide="monitor"></i><span>WorkBench On Omniplex D15U003</span></button>
         <div id="pxeWorkbenchTabs" class="vm-tabs hidden"><button type="button" class="vm-tab" id="pxeWorkbenchTab"><i data-lucide="monitor"></i><span>OptiPlex D15U003</span></button><button type="button" class="vm-tab hidden" id="pxeWorkbenchDisplayTab"><i data-lucide="monitor"></i><span>WorkBench</span></button></div>
         <button class="nav-item hypervisor-device-nav usb-device-nav" id="navUsbMap"><i data-lucide="usb"></i><span>USB</span></button>
         <button class="nav-item hypervisor-device-nav gpu-device-nav" id="navGpu"><i data-lucide="cpu"></i><span>GPU</span></button>
         <div id="vmTabs" class="vm-tabs hidden"><button type="button" class="vm-tab hypervisor-tab" data-uuid="server" data-name="Hypervisor" title="Hypervisor controls"><img id="hypervisorTabLogo" class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><span>Hypervisor</span></button><button type="button" class="vm-tab all-vms-tab" data-uuid="all" data-name="ALL VMs"><i data-lucide="layout-grid"></i><span>ALL VMs</span></button></div>
         <div id="fireTvTabs" class="vm-tabs hidden">
           <button type="button" class="vm-tab" id="fireTvHomeTab"><i data-lucide="monitor-play"></i><span>Fire TV</span></button>
           <button type="button" class="vm-tab" id="fireTvLayoutTab"><i data-lucide="layout-grid"></i><span>Projectivy</span></button>
         </div>
         <div id="remoteComputerTabs" class="vm-tabs hidden">
           <button type="button" class="vm-tab" data-computer-tab="server"><i data-lucide="monitor"></i><span>Remote PC</span></button>
           <button type="button" class="vm-tab" data-computer-tab="performance"><i data-lucide="cpu"></i><span>Performance</span></button>
         </div>
         <button class="nav-item workspace-compact" id="navUsers"><i data-lucide="users"></i><span>Users</span><em>03</em></button>
         <div class="side-spacer"></div>
         <button class="nav-item hardware-nav bridge-nav" id="navPcBridge"><img class="bridge-nav-logo" src="/pc-bridge-icon-master.png" alt="PC Bridge" /><span>PC Bridge</span></button>
         <button class="nav-item hardware-nav bridge-nav" id="navLinuxBridge"><img class="bridge-nav-logo" src="/linux-bridge-icon.png" alt="Linux Bridge" /><span>Linux Bridge</span></button>
         <button class="nav-item hardware-nav" id="navOmniRig"><img class="omnirig-nav-logo" src="/omnirig-icon-master.png" alt="OmniRig" /><span>OmniRig</span></button>
         <button class="nav-item hardware-nav" id="navDriver"><i data-lucide="network"></i><span>5G Godlike Driver</span></button>
      </aside>
      <main class="content">
        <section class="hero">
          <div><p class="eyebrow">New workload</p><h1>Build a virtual machine</h1><p>Choose an installer on this computer, shape the hardware, and launch it directly on XCP-ng.</p></div>
          <div id="dashboardResourceMini" class="dashboard-resource-mini hidden"></div>
        </section>

        <div id="createdVmStrip" class="created-vm-strip vm-progress-pane-removed" aria-hidden="true">
          <span class="created-vm-label">VMs in progress</span>
          <div id="createdVmList" class="created-vm-list"></div>
          <button type="button" id="newVmButton" class="new-vm-button" title="Create a new VM" aria-label="Create a new VM"><span>+</span></button>
        </div>

        <div id="setupModal" class="setup-modal-backdrop hidden">
        <form id="vmForm" class="tool-view setup-modal-form">
          <section class="panel step-panel" data-panel="1">
            <div class="panel-head"><div><p class="eyebrow">Connection</p><h2 id="setupHypervisorTitle">Your XCP</h2></div><span class="badge">Required</span></div>
            <div class="form-grid cols-2">
              <label><span>Host address</span><div class="input-wrap"><i data-lucide="server"></i><input id="host" value="192.0.2.153" required /></div><small>IP address or DNS name</small></label>
              <label><span>SSH port</span><div class="input-wrap"><i data-lucide="network"></i><input id="port" type="number" value="22" min="1" max="65535" required /></div></label>
              <label><span>Username</span><div class="input-wrap"><i data-lucide="shield-check"></i><input id="username" value="root" required /></div></label>
              <label><span>Password</span><div class="input-wrap"><i data-lucide="eye"></i><input id="password" type="password" autocomplete="current-password" required /><button type="button" class="icon-btn" id="togglePassword"><i data-lucide="eye-off"></i></button></div></label>
            </div>
            <div id="connectionResult" class="notice hidden"></div>
            <div class="actions"><button type="button" class="btn secondary" id="testConnection">Test connection</button><button type="button" class="btn primary" id="toConfigure" disabled>Continue <span>→</span></button></div>
          </section>

          <section class="panel step-panel hidden" data-panel="2">
            <div class="panel-head"><div><p class="eyebrow">Guest operating system</p><h2>Installation source</h2></div><span class="badge connected">Connected</span></div>
            <div class="iso-picker" id="isoPicker"><div class="iso-icon"><i data-lucide="disc-3"></i></div><div class="iso-copy"><b id="isoName">Choose an ISO installer</b><span id="isoPath">Select a local .iso file from this computer</span></div><button type="button" class="btn secondary" id="selectIso"><i data-lucide="folder-open"></i> Browse</button></div>
            <input id="iso" type="hidden" />

            <div class="section-rule"><span>Identity & platform</span></div>
            <div class="form-grid cols-2">
              <label><span>VM name</span><input id="vmName" placeholder="Windows 11 Workstation" required /></label>
              <label><span>OS template</span><div class="select-wrap"><select id="template" required><option value="">Connect to load templates</option></select><i data-lucide="chevron-down"></i></div></label>
              <label><span>Storage repository</span><div class="select-wrap"><select id="storage" required><option value="">Connect to load storage</option></select><i data-lucide="chevron-down"></i></div></label>
              <label><span>Virtual network</span><div class="select-wrap"><select id="network" required><option value="">Connect to load networks</option></select><i data-lucide="chevron-down"></i></div></label>
              <label><span>Firmware</span><div class="select-wrap"><select id="firmware"><option value="uefi">UEFI</option><option value="bios">Legacy BIOS</option></select><i data-lucide="chevron-down"></i></div></label>
              <label><span>Auto-start installer</span><div class="toggle-line"><input id="autoStart" type="checkbox" checked /><span class="toggle"></span><em>Start VM after creation</em></div></label>
              <label><span>Secure Boot</span><div class="toggle-line"><input id="secureBoot" type="checkbox" checked /><span class="toggle"></span><em>Recommended for Windows 11</em></div></label>
              <label><span>Virtual TPM 2.0</span><div class="toggle-line"><input id="vtpm" type="checkbox" checked /><span class="toggle"></span><em>Required by Windows 11</em></div></label>
            </div>

            <div class="section-rule"><span>Virtual hardware</span></div>
            <div class="resource-grid">
              <div class="resource-card"><div class="resource-title"><i data-lucide="cpu"></i><div><b>Processors</b><span id="cpuLimit">Virtual CPU cores</span></div><output id="cpuOut">4</output></div><input id="cpu" type="range" min="1" max="32" step="1" value="4" /></div>
              <div class="resource-card"><div class="resource-title"><i data-lucide="memory-stick"></i><div><b>Memory</b><span id="memoryLimit">Allocated RAM</span></div><output id="memoryOut">8 GB</output></div><input id="memory" type="range" min="2" max="128" step="2" value="8" /></div>
              <div class="resource-card"><div class="resource-title"><i data-lucide="hard-drive"></i><div><b>System disk</b><span id="diskLimit">Virtual capacity</span></div><output id="diskOut">80 GB</output></div><input id="disk" type="range" min="8" max="2048" step="8" value="80" /></div>
            </div>

            <div class="actions split"><button type="button" class="btn ghost" data-back="1">← Back</button><button type="button" class="btn primary" id="toReview">Review setup <span>→</span></button></div>
          </section>

          <section class="panel step-panel hidden" data-panel="3">
            <div class="panel-head"><div><p class="eyebrow">Final check</p><h2>Ready for launch</h2></div><span class="badge">Review</span></div>
            <div id="review" class="review-grid"></div>
            <label class="confirmation"><input id="confirmDeploy" type="checkbox" /><span><b>I understand this will upload the ISO and create resources on the XCP-ng host.</b><small>No existing VM or disk will be overwritten.</small></span></label>
            <div id="reviewDeploymentStatus" class="review-deployment-status hidden"><div><b id="reviewDeploymentMessage">Preparing virtual machine…</b><span id="reviewDeploymentPct">0%</span></div><div class="progress-track"><div id="reviewDeploymentBar"></div></div></div>
            <div id="reviewDeploymentResult" class="notice hidden"></div>
            <div class="actions split"><button type="button" class="btn ghost" data-back="2">← Back</button><button type="submit" class="btn launch" id="deploy" disabled><i data-lucide="rocket"></i> Create VM</button></div>
          </section>
        <button type="button" id="closeSetupModal" class="close-setup-modal" aria-label="Close VM Setup">×</button>
        </form>
        </div>

         <section id="usbTopologyView" class="panel tool-view usb-topology-view hidden">
           <div class="panel-head"><div><p class="eyebrow">Motherboard USB topology</p><h2>USB assignments</h2></div><div class="usb-header-actions"><button type="button" id="assignUsbDevice" class="btn secondary"><i data-lucide="check-circle-2"></i> Assign</button><button type="button" id="usbPassthroughButton" class="btn primary"><i data-lucide="usb"></i> USB Passthrough</button><button type="button" class="btn secondary" id="refreshUsbTopology"><i data-lucide="rotate-cw"></i> Refresh</button></div></div>
           <div id="usbRearMap" class="rear-usb-map"></div>
           <div class="usb-command-guide">
             <div class="usb-command-guide-title"><span class="usb-terminal-lights"><i></i><i></i><i></i></span><b>Ubuntu Bash · USB check and mount</b><span>Run inside the VM after assignment. Replace <code>/dev/sdb1</code> with the partition shown by <code>lsblk</code>.</span></div>
             <div class="usb-command-grid">
               <div class="usb-command-step"><em>$</em><span>1 · List USB devices</span><code>lsusb</code><button type="button" class="copy-command" data-copy="lsusb">Copy</button></div>
               <div class="usb-command-step"><em>$</em><span>2 · Find the disk</span><code>lsblk</code><button type="button" class="copy-command" data-copy="lsblk">Copy</button></div>
               <div class="usb-command-step"><em>$</em><span>3 · Create mount folder</span><code>sudo mkdir -p /mnt/usb</code><button type="button" class="copy-command" data-copy="sudo mkdir -p /mnt/usb">Copy</button></div>
               <div class="usb-command-step"><em>$</em><span>4 · Mount the partition</span><code>sudo mount /dev/sdb1 /mnt/usb</code><button type="button" class="copy-command" data-copy="sudo mount /dev/sdb1 /mnt/usb">Copy</button></div>
             </div>
           </div>
           <div id="usbTopologyResult" class="notice hidden"></div>
         </section>

         <section id="bridgeBuilderView" class="panel tool-view bridge-builder-view hidden">
           <div class="bridge-builder-hero">
             <div class="bridge-builder-emblem"><img id="bridgeBuilderIcon" src="/pc-bridge-icon-master.png" alt="PC Bridge logo" /></div>
             <div><p class="eyebrow">Guest access utility</p><h2 id="bridgeBuilderTitle">PC Bridge</h2><p id="bridgeBuilderDescription"></p></div>
           </div>
           <div class="bridge-builder-body">
             <div class="bridge-builder-copy"><h3>What it does</h3><p id="bridgeBuilderPurpose"></p><h3>How to use it</h3><ol id="bridgeBuilderInstructions"></ol></div>
             <div class="bridge-builder-action"><i data-lucide="folder-open"></i><b>Choose where to create it</b><span id="bridgeBuilderOutputHint"></span><button type="button" class="btn primary" id="buildBridgeArtifact"><i data-lucide="folder-open"></i> Choose folder &amp; create</button></div>
           </div>
           <div id="bridgeBuilderResult" class="notice hidden"></div>
         </section>

         <section id="omniRigView" class="panel tool-view omnirig-view hidden">
           <div class="omnirig-hero">
             <div class="omnirig-emblem"><img src="/omnirig-icon-master.png" alt="OmniRig logo" /></div>
             <div><p class="eyebrow">Integrated development-rig manager</p><h2>OmniRig</h2><p>Build and repair complete Windows and Ubuntu AI development stacks on this computer or a selected virtual machine.</p></div>
           </div>
           <div class="omnirig-catalog">
              <label class="omnirig-catalog-select"><span>Computer RIG</span><select id="omniRigRigSelect"><option value="">Select a Computer RIG</option><option value="windows">Windows Rig</option><option value="windows2">Windows Rig 2</option><option value="windowsgguf">Qwen GGUF Windows</option><option value="qwen27bq4km">Qwen Q4_K_M (27B) Windows</option><option value="flux2klein4b">Flux 2 Klein (4B)</option><option value="trellis2windows">Trellis 2 Windows</option><option value="rigify">Rigify</option><option value="kicadai">KiCad AI Rig (8B)</option><option value="ubuntu">Ubuntu Rig</option></select></label>
             <div id="omniRigRigPreview" class="omnirig-card-preview"><div class="omnirig-preview-empty"><i data-lucide="panel-right"></i><span>Select a rig to see its installation card.</span></div>
               <article class="omnirig-rig-card hidden" data-omnirig-card="windows"><i data-lucide="monitor"></i><div><b>Windows Rig</b><span>VS Code, Cline, Ollama, GPT-OSS, Git, Node.js, and Python.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>24 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>50 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="windows">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="windows">Uninstall</button><button type="button" class="btn" id="installWindowsInferenceBenchmark">Inference Benchmarking</button></div></article>
               <article class="omnirig-rig-card hidden" data-omnirig-card="windows2"><i data-lucide="monitor-cog"></i><div><b>Windows Rig 2</b><span>Qwen-Image 2.1, CUDA PyTorch, Diffusers, Transformers, and a native GPU image generator.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>48 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>80 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="windows2">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="windows2">Uninstall</button><button type="button" class="btn" id="installWindows2InferenceBenchmark">Inference Benchmarking</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="windowsgguf"><i data-lucide="monitor-cog"></i><div><b>Qwen GGUF Windows</b><span>Qwen-Image 2.1 Q4_K_M through Unsloth, sized for 12–16 GB NVIDIA GPUs.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>24 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>40 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="windowsgguf">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="windowsgguf">Uninstall</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="qwen27bq4km"><i data-lucide="monitor-cog"></i><div><b>Qwen Q4_K_M (27B) Windows</b><span>Qwen3.8-27B chat and image understanding through llama.cpp, with automatic CUDA memory fitting and efficient quantized caching.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>32 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>40 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="qwen27bq4km">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="qwen27bq4km">Uninstall</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="flux2klein4b"><i data-lucide="monitor-cog"></i><div><b>Flux 2 Klein (4B)</b><span>Fast local GPU image generation and reference-image editing using the official Apache 2.0 model.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>24 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>45 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="flux2klein4b">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="flux2klein4b">Uninstall</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="trellis2windows"><i data-lucide="box"></i><div><b>Trellis 2 Windows</b><span>Create textured GLB characters for Rigify. The guided export emphasizes upright A/T poses, separated limbs, clean backgrounds, and animation-ready geometry.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>32 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>80 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="trellis2windows">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="trellis2windows">Uninstall</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="rigify"><i data-lucide="bone"></i><div><b>Rigify</b><span>Geometry-aware automatic rigging with the official SkinTokens TokenRig model, plus a professional Blender workspace for inspection and corrections.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>4 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>16 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>18 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="rigify">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="rigify">Uninstall</button></div></article>
                <article class="omnirig-rig-card hidden" data-omnirig-card="kicadai"><i data-lucide="circuit-board"></i><div><b>KiCad AI Rig (8B)</b><span>Local AI-assisted circuit architecture, editable SKiDL schematics, KiCad project workspaces, and automated ERC/DRC reports.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>16 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>20 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="kicadai">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="kicadai">Uninstall</button></div></article>
               <article class="omnirig-rig-card hidden" data-omnirig-card="ubuntu"><i data-lucide="cloud"></i><div><b>Ubuntu Rig</b><span>VS Code, Cline, Ollama, Docker, OpenSSH, build tools, and NVIDIA support.</span></div><div class="omnirig-requirements"><div class="resource-mini cpu-mini"><i data-lucide="cpu"></i><span>CPU</span><strong>8 cores</strong></div><div class="resource-mini"><i data-lucide="memory-stick"></i><span>RAM</span><strong>24 GB</strong></div><div class="resource-mini storage-mini"><i data-lucide="hard-drive"></i><span>Storage</span><strong>50 GB</strong></div></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-rig="ubuntu">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="ubuntu">Uninstall</button><button type="button" class="btn" id="installInferenceBenchmark">Inference Benchmarking</button></div></article>
             </div>
             <label class="omnirig-catalog-select"><span>Add-ons</span><select id="omniRigAddonSelect"><option value="">Select an add-on</option><option value="qwen-gguf-windows-addon">Qwen GGUF Windows Addon</option></select></label>
             <div id="omniRigAddonPreview" class="omnirig-card-preview addon-preview"><div class="omnirig-preview-empty"><i data-lucide="puzzle"></i><span>Select an add-on to see its installation card.</span></div><article class="omnirig-rig-card hidden" data-omnirig-addon-card="qwen-gguf-windows-addon"><i data-lucide="smartphone"></i><div><b>Qwen GGUF Windows Addon</b><span>Operate Qwen GGUF from Android through a private Tailscale PWA.</span></div><div class="omnirig-rig-actions"><button type="button" class="btn primary" data-omnirig-addon="qwen-gguf-windows-addon">Install</button><button type="button" class="btn danger" data-omnirig-uninstall="qwen-gguf-windows-addon">Uninstall</button></div><div id="omniRigAddonAccess" class="omnirig-addon-access hidden"><img id="omniRigAddonQr" alt="Qwen GGUF Windows Android QR code" /><div><b>Install on Android</b><a id="omniRigAddonLink" target="_blank" rel="noreferrer"></a><small>Connect Android to the same Tailscale network, scan this code, then choose Install app.</small></div></div></article></div>
           </div>
           <section id="omniRigVmChooser" class="omnirig-vm-chooser hidden"><div class="omnirig-modal-card"><header><div><span>OmniRig destination</span><b id="omniRigVmChooserTitle">Select a virtual machine</b></div><button type="button" id="closeOmniRigVmChooser" aria-label="Close VM selection">×</button></header><div id="omniRigVmList" class="omnirig-vm-list"></div>
           <section id="omniRigConnection" class="omnirig-connection hidden">
             <header><div><span id="omniRigConnectionKind">Guest SSH connection</span><b id="omniRigConnectionTitle">Connect to the selected VM</b></div></header>
             <div class="omnirig-fields"><label><span>VM address</span><input id="omniRigHost" placeholder="192.0.2.88" /></label><label><span>SSH port</span><input id="omniRigPort" type="number" value="22" min="1" max="65535" /></label><label><span id="omniRigUsernameLabel">Guest username</span><input id="omniRigUsername" placeholder="jon" /></label><label><span id="omniRigPasswordLabel">Password (only if SSH requires it)</span><input id="omniRigPassword" type="password" autocomplete="current-password" /></label></div>
             <div id="omniRigLiveStatus" class="omnirig-live-status hidden"><span class="omnirig-live-pulse"></span><div><b id="omniRigLiveTitle">Rig installer is running</b><small id="omniRigLiveStage">Preparing installation…</small></div><time id="omniRigElapsed">0:00</time></div>
             <div class="omnirig-install-actions"><button type="button" class="btn primary" id="installOmniRig">Install selected rig</button><span id="omniRigInstallHint">The VM must be on and guest SSH must be enabled.</span></div>
           </section>
           </div></section>
           <div class="omnirig-console"><header><span></span><span></span><span></span><b>OMNIRIG ACTIVITY</b></header><pre id="omniRigLog">Select a target machine and development rig.</pre></div>
         </section>

         <section id="driverView" class="panel tool-view driver-view hidden">
          <div class="driver-hero">
            <div class="driver-emblem"><i data-lucide="network"></i><span>5G</span></div>
            <div><p class="eyebrow">Realtek RTL8126</p><h2>5G Godlike Driver</h2><p>Prepare the Ventoy USB with the corrected XCP-ng 8.3 driver set and the automated x7 installer.</p></div>
          </div>
          <div class="driver-grid">
            <div class="driver-action-card">
              <div class="card-number">01</div><div><b>Prepare Ventoy USB</b><span>Copies x7, r8125 9.018, and r8126 10.018 to the USB root.</span></div>
              <button type="button" class="btn launch" id="prepareDriver"><i data-lucide="hard-drive"></i> Put x7 on USB</button>
            </div>
            <div class="terminal-card">
              <div class="terminal-head"><span></span><span></span><span></span><b>XCP-ng local terminal</b></div>
              <div class="command-row"><em>1</em><code>mkdir -p /mnt/ventoy</code><button type="button" class="copy-command" data-copy="mkdir -p /mnt/ventoy">Copy</button></div>
              <div class="command-row"><em>2</em><code>mount -t ntfs -o ro /dev/sda1 /mnt/ventoy</code><button type="button" class="copy-command" data-copy="mount -t ntfs -o ro /dev/sda1 /mnt/ventoy">Copy</button></div>
              <div class="command-row run-row"><em>3</em><code>bash /mnt/ventoy/x7</code><button type="button" class="copy-command" data-copy="bash /mnt/ventoy/x7">Copy</button></div>
            </div>
          </div>
          <div id="driverResult" class="notice hidden"></div>
          <div class="driver-foot"><i data-lucide="shield-check"></i><span>x7 installs both required RPMs, refreshes dependencies and initramfs, rescans XAPI interfaces, and reboots only after every step succeeds.</span></div>
         </section>

         <section id="gpuView" class="panel tool-view gpu-view hidden">
           <div class="gpu-hero">
             <div class="gpu-emblem"><i data-lucide="cpu"></i><span>16 GB</span></div>
             <div><p class="eyebrow">NVIDIA GPU passthrough</p><h2>GeForce 16 GB</h2><p>Pass the physical NVIDIA graphics card through to Windows 11 AI and verify GPU acceleration.</p></div>
             <div class="gpu-passthrough-actions"><button type="button" class="btn launch gpu-passthrough-button" id="configureGpuPassthrough"><i data-lucide="settings"></i> GPU Passthrough Setup</button><button type="button" id="switchGpuPassthrough" class="btn secondary"><i data-lucide="rotate-cw"></i> Switch GPU Passthrough</button></div>
           </div>
           <div id="gpuAssignment" class="gpu-assignment"><span class="spinner"></span><div><small>Current assignment</small><b>Checking XCP-ng…</b></div></div>
           <ol class="gpu-steps">
             <li><span>1</span><div><b>Enable virtualization I/O</b><p>Enable IOMMU/VT-d or AMD-Vi in the physical server’s BIOS.</p></div></li>
             <li><span>2</span><div><b>Configure PCI passthrough</b><p>Configure XCP-ng PCI passthrough for the NVIDIA GPU.</p></div></li>
             <li><span>3</span><div><b>Assign the GPU to Windows</b><p>Assign the GPU—and usually its HDMI/audio PCI function—to Windows 11 AI.</p></div></li>
             <li><span>4</span><div><b>Install the NVIDIA driver</b><p>Start Windows and install the matching NVIDIA driver.</p></div></li>
             <li><span>5</span><div><b>Verify GPU detection</b><p>Confirm <code>nvidia-smi</code> detects the GPU.</p></div></li>
             <li><span>6</span><div><b>Test the AI workload</b><p>Restart Ollama and test GPT-OSS.</p></div></li>
           </ol>
           <div id="gpuPassthroughResult" class="notice hidden"></div>
         </section>

         <section id="consoleView" class="tool-view dashboard-view hidden">
           <button type="button" id="navVm" class="btn primary dashboard-vm-setup-button"><i data-lucide="box"></i> VM Setup</button>
           <div class="dashboard-toolbar">
             <div><span id="consoleVmName" class="hidden">ALL VMs</span></div>
             <div id="dashboardVmActions" class="dashboard-vm-actions hidden">
               <div id="dashboardPowerRow" class="dashboard-power-row hidden"><button type="button" id="dashboardPowerOff" class="btn danger"><i data-lucide="power"></i> Power Off</button><button type="button" id="dashboardRestart" class="btn secondary"><i data-lucide="rotate-cw"></i> Restart</button><button type="button" id="dashboardDeleteVm" class="btn danger"><i data-lucide="trash-2"></i> Delete VM</button></div>
               <small id="dashboardPowerStatus"></small>
               <section id="serverActionLog" class="server-action-log"><header><b>Server activity record</b><div class="server-log-header-actions"><span>Newest first</span><button type="button" id="saveServerLog">Save</button><button type="button" id="clearServerLog">Clear</button></div></header><div id="serverActionLogEntries" class="server-action-log-entries"></div></section>
             </div>
           </div>
           <div id="dashboardGrid" class="dashboard-grid"></div>
         </section>

         ${fireTvMarkup}
         <section id="fireTvHome" class="panel tool-view hidden">
           <h2>Fire TV</h2>
           <form id="fireTvConnect">
             <button type="button" class="btn secondary" id="discoverFireTv">Discover Fire TV</button>
             <p id="fireTvDiscoveryStatus" role="status"></p>
             <div id="fireTvDiscoveryResults"></div>
             <label><span>Fire TV IP address</span><input id="fireTvConnectAddress" placeholder="Enter an IP or select a discovery result" required></label>
             <div class="fire-tv-connect-actions">
               <button type="submit" class="btn primary">Connect to Fire TV</button>
               <button type="button" class="btn secondary" id="installFireTvProjectivy" disabled>Install or Update Projectivy</button>
             </div>
             <p id="fireTvConnectionStatus" role="status"></p>
           </form>
           <label class="fire-tv-layout-picker"><span>OmniRig layout</span>
             <select id="fireTvLayoutSelect" aria-label="Fire TV layouts from OmniRig"><option value="" disabled selected>Choose a Fire TV layout</option></select>
           </label>
         </section>
         <section id="pxeServerView" class="panel tool-view hidden">
           <a href="#omnirig" id="pxeOmniRigLink">Open OmniRig</a>
           <div id="pxeFormHome"></div>
           <form id="pxeServerForm" class="hidden">
             <div class="pxe-discovery-controls">
               <div id="pxeNetworkPreset" role="group" aria-label="PXE server network" style="display:flex;gap:1rem;flex-wrap:wrap">
                 <label style="display:flex;align-items:center;gap:.35rem"><input type="radio" name="pxeNetwork" value="192.0.2.77" /> Ethernet</label>
                 <label style="display:flex;align-items:center;gap:.35rem"><input type="radio" name="pxeNetwork" value="192.0.2.216" /> WiFi (needs fixed)</label>
               </div>
               <button class="btn secondary" type="button" id="discoverPxeClients">Discover OptiPlex</button>
             </div>
             <label id="pxeDiscoveredClients" class="hidden"><span>Detected UEFI PXE devices</span><select id="pxeDiscoveredMac"></select></label>
             <p>Boot Ubuntu over Ethernet, confirm the 256 GB SSD, then install WorkBench automatically.</p>
             <div class="form-grid cols-2">
               <label><span>Ubuntu Server ISO path</span><input id="pxeIso" value="C:/HyperBridge/ubuntu-26.04.1-live-server-amd64.iso" /></label>
               <label><span>WorkBench source archive path</span><input id="pxeArchive" value="C:/HyperBridge/workbench-ubuntu-source.tar.gz" /></label>
             </div>
             <p>Start Server prepares and serves the installer to the selected OptiPlex over the local network.</p>
             <div class="form-grid cols-2">
               <label><span>Server LAN IPv4</span><input name="address" value="192.0.2.216" required /></label>
               <label><span>OptiPlex MAC address</span><input name="mac" required /></label>
               <label><span>Installer output folder</span><input name="directory" value="C:/HyperBridge/pxe-installer" required /></label>
               <label><span>Path to snponly.efi</span><input name="loader" value="C:/HyperBridge/snponly.efi" required /></label>
             </div>
             <div class="omnirig-rig-actions"><button class="btn primary" id="startPxeServer" type="submit">Start Server</button><button class="btn danger" id="stopPxeServer" type="button">Stop Server</button></div>
             <p id="pxeServerStatus" role="status">Server stopped.</p>
             <label><span>Installed OptiPlex IPv4</span><input id="pxeWorkbenchAddress" placeholder="Detected after installation" /></label>
           </form>
         </section>
         <section id="pxeWorkbenchDisplay" class="panel tool-view console-view hidden">
           <form id="pxeDisplayConnect" class="console-toolbar">
             <label><span>OptiPlex Ubuntu password</span><input id="pxeDisplayPassword" type="password" autocomplete="current-password" required /></label>
             <button type="submit" class="btn primary">View Screen</button>
           </form>
           <p id="pxeDisplayStatus" role="status"></p>
           <div id="pxeDisplayScreen" class="console-frame-wrap"></div>
         </section>
         <section id="remoteComputerView" class="panel tool-view hidden">
           <div class="dashboard-toolbar">
             <p id="remoteComputerStatus"></p>
             <button type="button" id="removeRemoteComputer" class="btn danger" disabled>Remove Computer</button>
           </div>
         </section>
         <section id="usersView" class="panel tool-view users-view hidden">
           <div class="panel-head"><div><p class="eyebrow">Guest accounts</p><h2>Create a user inside a VM</h2><p class="users-copy">Choose the machine first. HyperBridge connects directly to that guest and creates a native Windows or Linux account.</p></div><span class="badge">Per VM</span></div>
           <form id="guestUserForm">
             <div class="form-grid cols-2">
               <label><span>Apply user to VM</span><div class="select-wrap"><select id="userVm" required><option value="">Connect to load VMs</option></select><i data-lucide="chevron-down"></i></div></label>
               <label><span>Guest operating system</span><div class="select-wrap"><select id="userOs"><option value="windows">Windows</option><option value="linux">Linux</option></select><i data-lucide="chevron-down"></i></div></label>
               <label><span>VM IP address or hostname</span><input id="guestHost" placeholder="192.0.2.160" required /></label>
               <label><span>Guest SSH port</span><input id="guestPort" type="number" value="22" min="1" max="65535" required /></label>
               <label><span>Guest administrator</span><input id="guestAdmin" placeholder="Administrator or root" required /></label>
               <label><span>Administrator password</span><input id="guestAdminPassword" type="password" autocomplete="current-password" required /></label>
             </div>
             <div class="section-rule"><span>New guest account</span></div>
             <div class="form-grid cols-2">
               <label><span>New username</span><input id="newGuestUsername" required /></label>
               <label><span>New password</span><input id="newGuestPassword" type="password" autocomplete="new-password" required /></label>
               <label class="user-admin-toggle"><span>Permissions</span><div class="toggle-line"><input id="newGuestAdmin" type="checkbox" /><span class="toggle"></span><em>Make this user an administrator</em></div></label>
             </div>
             <div id="guestUserResult" class="notice hidden"></div>
             <div class="actions"><button type="submit" class="btn primary" id="createGuestUser"><i data-lucide="users"></i> Create user in selected VM</button></div>
           </form>
         </section>

         <section id="finishSetupView" class="panel tool-view finish-setup-view hidden">
            <div class="finish-head"><div><p class="eyebrow">OS installation</p><h2 id="finishVmName">Virtual machine</h2></div><div class="finish-actions"><div id="activeVmSetupHeader" class="active-vm-setup-header hidden"><button type="button" id="resumeActiveVmSetup"><span>Setup in progress</span><b id="activeVmSetupName">Virtual machine</b></button><button type="button" id="removeActiveVmSetup" aria-label="Remove unfinished VM setup" title="Remove from VM setup">×</button></div><button type="button" class="btn ghost" id="backToVmSetup">Back</button><button type="button" class="btn primary" id="startFinishVm">Start installer</button></div></div>
           <div class="finish-layout">
             <div class="native-console">
                <div class="native-console-top"><span class="console-light"></span><b>Direct VM display</b><em id="finishVmState">Ready to connect</em><button type="button" id="connectDisplay">Open display</button><button type="button" id="sendCtrlAltDel" disabled>Ctrl+Alt+Del</button></div>
               <div class="native-console-screen" id="nativeConsoleScreen">
                 <div class="install-state-badge" id="installStateBadge"><i></i><span>Ready</span></div>
                 <i data-lucide="monitor-play"></i><b id="consoleMachineName">Windows 11 AI</b>
                 <strong id="installStage">Ready to install Windows</strong>
                 <span id="installDetail">Start the installer and complete operating-system setup.</span>
                 <button type="button" id="powerOnVm" class="vm-power-on hidden"><i data-lucide="power"></i><span><b>Power On</b><small>Start this virtual machine</small></span></button>
                 <div class="install-activity"><div id="installActivityBar"></div></div>
                 <small id="installElapsed">Not started</small>
               </div>
               <div id="rfbScreen" class="rfb-screen hidden"></div>
             </div>
              <aside class="setup-checklist">
                <h3 id="setupChecklistTitle">VM setup</h3>
                <button type="button" id="setupStartHere" class="setup-start-here hidden" aria-label="Start VM setup"><strong>Start Here</strong><span>↓</span></button>
                <button type="button" id="setupConnectTask" class="setup-task done" data-open-stage="1"><span>1</span><div><b>Connect</b><small>XCP-ng host credentials</small></div></button>
                <button type="button" id="setupConfigureTask" class="setup-task done" data-open-stage="2"><span>2</span><div><b>Configure</b><small>Installer and virtual hardware</small></div></button>
                <button type="button" id="setupReviewTask" class="setup-task done" data-open-stage="3"><span>3</span><div><b>Review</b><small>Deployment choices</small></div></button>
                <div class="setup-task active" id="setupVmTask"><span>4</span><div><b id="setupVmTaskName">Virtual machine</b><small id="setupVmTaskDetail">Continue OS installation</small></div></div>
                <button type="button" id="markDesktopReady" class="confirm-os-installed hidden"><span>✓</span><div><b>Confirm OS Installed</b><small>Finish setup after Windows reaches the desktop</small></div></button>
              </aside>
           </div>
         </section>

        <section id="progressPanel" class="panel progress-panel hidden">
          <div class="panel-head"><div><p class="eyebrow">Deployment</p><h2 id="progressTitle">Preparing to launch</h2></div><span id="progressPct" class="badge connected">0%</span></div>
          <div class="progress-track"><div id="progressBar"></div></div>
          <p id="progressMessage">Validating configuration…</p>
          <div id="deploymentResult" class="notice hidden"></div>
        </section>
       </main>
     </div>
     <div id="windowsInstallModal" class="modal-backdrop hidden">
       <section class="install-modal" role="dialog" aria-modal="true" aria-labelledby="installModalTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Unattended installation</p><h2 id="installModalTitle">Windows account setup</h2></div><button type="button" id="closeInstallModal">×</button></div>
         <p class="install-modal-copy">HyperBridge will use these details to complete Windows Setup and prepare the login.</p>
         <div class="form-grid cols-2">
           <label><span>Windows username</span><input id="windowsUsername" value="XCPUser" autocomplete="username" /></label>
           <label><span>Computer name</span><input id="windowsComputerName" value="WIN11-AI" maxlength="15" /></label>
           <label><span>Windows password</span><div class="password-field"><input id="windowsPassword" type="password" autocomplete="new-password" /><button type="button" class="password-eye" id="toggleWindowsPassword" aria-label="Show Windows password"><i data-lucide="eye"></i></button></div></label>
           <label><span>Confirm password</span><div class="password-field"><input id="windowsPasswordConfirm" type="password" autocomplete="new-password" /><button type="button" class="password-eye" id="toggleWindowsPasswordConfirm" aria-label="Show confirmed password"><i data-lucide="eye"></i></button></div></label>
         </div>
         <div id="installModalError" class="modal-error hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelInstallModal">Cancel</button><button type="button" class="btn primary" id="confirmWindowsInstall">Begin unattended install</button></div>
       </section>
     </div>
     <div id="gpuWarningModal" class="modal-backdrop hidden">
       <section class="install-modal" role="dialog" aria-modal="true" aria-labelledby="gpuWarningTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Display warning</p><h2 id="gpuWarningTitle">GPU passthrough can remove local video</h2></div><button type="button" id="closeGpuWarning">×</button></div>
         <p class="install-modal-copy" id="gpuWarningCopy">XCP-ng will hand the NVIDIA card to Windows 11 AI. If the server monitor is connected to that card by HDMI or DisplayPort, the XCP-ng screen will go black after the host restarts.</p>
         <div class="notice error"><i data-lucide="circle-alert"></i><div><b id="gpuWarningNoticeTitle">Before continuing</b><span id="gpuWarningNoticeCopy">Use another display adapter for the XCP-ng console, or be ready to manage the server remotely.</span></div></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelGpuWarning">Cancel</button><button type="button" class="btn primary" id="confirmGpuPassthrough">I understand — continue</button></div>
       </section>
     </div>
     <div id="gpuVmModal" class="modal-backdrop hidden">
       <section class="install-modal delete-vm-modal" role="dialog" aria-modal="true" aria-labelledby="gpuVmTitle">
         <div class="install-modal-head"><div><p class="eyebrow">GPU destination</p><h2 id="gpuVmTitle">Select a VM on XCP</h2></div><button type="button" id="closeGpuVmModal">×</button></div>
         <p class="install-modal-copy">Choose the halted VM that should receive the GeForce 16 GB card and its NVIDIA audio function.</p>
         <div class="notice error gpu-power-warning"><i data-lucide="circle-alert"></i><div><b>Shut down the destination VM first</b><span><strong id="gpuVmPowerWarningName">The selected machine</strong> must be completely powered off. Restart, sleep, pause, and the Windows shutdown screen are not sufficient.</span></div></div>
         <div id="gpuVmList" class="delete-vm-list"><div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div></div>
         <div id="gpuVmResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelGpuVm">Cancel</button><button type="button" class="btn primary" id="applyGpuVm" disabled>Apply GPU passthrough</button></div>
       </section>
     </div>
     <div id="switchGpuModal" class="modal-backdrop hidden">
       <section class="install-modal switch-gpu-modal" role="dialog" aria-modal="true" aria-labelledby="switchGpuTitle">
         <div class="install-modal-head"><div><p class="eyebrow">GPU passthrough</p><h2 id="switchGpuTitle">Switch the GeForce to another VM</h2></div><button type="button" id="closeSwitchGpuModal">×</button></div>
         <p class="install-modal-copy">HyperBridge will detach the NVIDIA GPU and audio function from their current VM, preserve unrelated PCI devices, and assign the GPU to the selected destination.</p>
         <ol class="switch-gpu-steps">
           <li><span>1</span><div><b>Shut down both VMs</b><small>The current GPU VM and destination VM must be completely halted.</small></div></li>
           <li><span>2</span><div><b>Select the destination</b><small>Choose the VM that should receive the GeForce card.</small></div></li>
           <li><span>3</span><div><b>Move the PCI functions</b><small>HyperBridge removes the NVIDIA functions from the old VM and assigns them to the new VM.</small></div></li>
           <li><span>4</span><div><b>Start and verify</b><small>Start the destination, install its NVIDIA driver if needed, and run <code>nvidia-smi</code>.</small></div></li>
         </ol>
         <label class="switch-gpu-select"><span>Destination VM on XCP</span><div class="select-wrap"><select id="switchGpuVm"><option value="">Loading VMs…</option></select><i data-lucide="chevron-down"></i></div><small id="switchGpuCurrent">Current assignment: checking…</small></label>
         <div class="notice error"><i data-lucide="circle-alert"></i><div><b>Both machines must be powered off</b><span>The switch will stop if either the current GPU VM or selected destination is still running.</span></div></div>
         <div id="switchGpuResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelSwitchGpu">Cancel</button><button type="button" class="btn primary" id="applySwitchGpu" disabled>Switch GPU Passthrough</button></div>
       </section>
     </div>
     <div id="osInstalledModal" class="modal-backdrop hidden">
       <section class="install-modal" role="dialog" aria-modal="true" aria-labelledby="osInstalledTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Complete VM setup</p><h2 id="osInstalledTitle">Create the VM tab?</h2></div><button type="button" id="closeOsInstalledModal">×</button></div>
         <p class="install-modal-copy">Confirm that the operating-system desktop is installed and working. HyperBridge will remove this machine from <b>VMs in progress</b> and create its permanent tab inside the <b>VM</b> card.</p>
         <div id="osInstalledResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelOsInstalled">Cancel</button><button type="button" class="btn primary" id="confirmOsInstalled">Create VM tab</button></div>
       </section>
     </div>
     <div id="vmContextMenu" class="vm-context-menu hidden"><button type="button" id="openMonitorControls"><i data-lucide="sliders-horizontal"></i><span><b>Monitor &amp; Controls</b><small>Performance and VM controls</small></span></button><button type="button" id="openRemoteDesktopWeb"><i data-lucide="monitor"></i><span><b>Remote Desktop (Web Tab)</b><small>Open in your browser</small></span></button><button type="button" id="keepVmOff"><i data-lucide="power"></i><span><b>Shut Down and Keep Off</b><small>Remain halted until manually started</small></span></button><button type="button" id="restartVm"><i data-lucide="rotate-cw"></i><span><b>Restart VM</b><small>Shut down and start again</small></span></button></div>
     <div id="progressContextMenu" class="vm-context-menu progress-context-menu hidden"><button type="button" id="cancelVmProgress"><i data-lucide="trash-2"></i><span><b>Cancel setup</b><small>Remove from VMs in progress</small></span></button></div>
     <div id="usbServerModal" class="modal-backdrop hidden">
       <section class="install-modal usb-server-modal" role="dialog" aria-modal="true" aria-labelledby="usbServerTitle">
         <div class="install-modal-head"><div><p class="eyebrow">USB passthrough</p><h2 id="usbServerTitle">Select the VM server</h2></div><button type="button" id="closeUsbServerModal">×</button></div>
         <p class="install-modal-copy">Choose the server that physically has the USB device connected.</p>
         <div class="usb-server-list">
           <button type="button" data-usb-platform="xcp"><img class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><span><b>XCP</b><small>Configure USB passthrough</small></span></button>
           <button type="button" data-usb-platform="proxmox">${brandSvg(siProxmox)}<span><b>Proxmox</b><small>Select this server</small></span></button>
           <button type="button" data-usb-platform="truenas">${brandSvg(siTruenas)}<span><b>TrueNAS</b><small>Select this server</small></span></button>
           <button type="button" data-usb-platform="virtualbox">${brandSvg(siVirtualbox)}<span><b>VirtualBox</b><small>Select this server</small></span></button>
         </div>
         <div id="usbServerNotice" class="notice hidden"></div>
       </section>
     </div>
     <div id="usbVmModal" class="modal-backdrop hidden">
       <section class="install-modal delete-vm-modal" role="dialog" aria-modal="true" aria-labelledby="usbVmTitle">
         <div class="install-modal-head"><div><p class="eyebrow">USB destination</p><h2 id="usbVmTitle">Select a VM on XCP</h2></div><button type="button" id="closeUsbVmModal">×</button></div>
         <p class="install-modal-copy">Choose the exact VM that should receive the physical USB device connected to the XCP-ng server.</p>
         <div class="notice error usb-power-warning"><i data-lucide="circle-alert"></i><div><b>The VM needs to be off</b><span>Completely power off the destination VM before assigning direct USB hardware.</span></div></div>
         <div id="usbVmList" class="delete-vm-list"><div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div></div>
         <div id="usbVmResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelUsbVm">Cancel</button><button type="button" class="btn primary" id="continueUsbVm" disabled>Choose USB device</button></div>
       </section>
     </div>
     <div id="wholeUsbModal" class="modal-backdrop hidden">
       <section class="install-modal whole-usb-modal" role="dialog" aria-modal="true" aria-labelledby="wholeUsbTitle">
         <div class="install-modal-head"><div><p class="eyebrow">PCI passthrough</p><h2 id="wholeUsbTitle">Assign an entire USB controller</h2></div><button type="button" id="closeWholeUsbModal">×</button></div>
         <div id="wholeUsbControllerSummary" class="controller-summary"></div>
         <div class="whole-usb-destination"><span>Controller destination</span><div id="wholeUsbVmList" class="delete-vm-list"><div class="usb-empty">Select a USB device first.</div></div></div>
         <div id="wholeUsbPowerWarning" class="notice error usb-power-warning"><i data-lucide="circle-alert"></i><div><b>The destination VM needs to be off</b><span>Whole-controller PCI passthrough cannot be changed while the selected VM is running.</span></div></div>
         <label id="wholeUsbRestartConfirm" class="controller-confirm"><input id="confirmWholeUsb" type="checkbox" /><span>I understand XCP needs to be restarted after this controller is prepared.</span></label>
         <div id="wholeUsbResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelWholeUsb">Cancel</button><button type="button" class="btn primary" id="applyWholeUsb" disabled>Configure whole controller</button></div>
       </section>
     </div>
     <div id="wholeUsbSuccessModal" class="modal-backdrop hidden">
       <section class="install-modal" role="dialog" aria-modal="true" aria-labelledby="wholeUsbSuccessTitle">
         <div class="install-modal-head"><div><p class="eyebrow">USB controller</p><h2 id="wholeUsbSuccessTitle">Controller preparation successful</h2></div><button type="button" id="closeWholeUsbSuccess">×</button></div>
         <div class="notice success"><i data-lucide="check-circle-2"></i><div><b id="wholeUsbSuccessHeading">Configuration saved successfully</b><span id="wholeUsbSuccessMessage">XCP needs to be restarted before completing the assignment.</span></div></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="doneWholeUsbSuccess">Done</button><button type="button" class="btn danger hidden" id="restartAfterWholeUsb"><i data-lucide="rotate-cw"></i> Restart XCP</button></div>
       </section>
     </div>
     <div id="usbControllerSettingsModal" class="modal-backdrop hidden">
       <section class="install-modal usb-controller-settings-modal" role="dialog" aria-modal="true" aria-labelledby="usbControllerSettingsTitle">
         <div class="install-modal-head"><div><p class="eyebrow">USB tools</p><h2 id="usbControllerSettingsTitle">USB listener</h2></div><button type="button" id="closeUsbControllerSettings">×</button></div>
         <div class="usb-listener-workspace">
           <section id="usbListenerPanel" class="usb-live-listener">
             <div><p class="eyebrow">Live port mapper</p><h3>Listen for a USB device</h3><span>Select the USB, start listening, then click its physical port on the board.</span></div>
             <div class="usb-live-listener-controls"><select id="usbListenDevice" aria-label="USB device to listen for"><option value="">Choose a USB device</option></select><div class="usb-live-listener-actions"><button type="button" class="btn secondary" id="refreshUsbListenerDevices"><i data-lucide="rotate-cw"></i> Scan</button><button type="button" class="btn secondary" id="toggleUsbListener"><i data-lucide="radio"></i> Listen</button></div></div>
             <div id="usbListenerOutput" class="usb-listener-output idle"><i data-lucide="radio"></i><div><small>LISTENER READY</small><b>Choose a device to begin</b><span>Its live controller and USB path will appear here.</span></div></div>
           </section>
           <div id="usbRearMapModal" class="rear-usb-map usb-listener-rear-map"></div>
         </div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelUsbControllerSettings">Close</button></div>
       </section>
     </div>
     <div id="usbPassthroughChoiceModal" class="modal-backdrop hidden">
       <section class="install-modal usb-passthrough-choice-modal" role="dialog" aria-modal="true" aria-labelledby="usbPassthroughChoiceTitle">
         <div class="install-modal-head"><div><p class="eyebrow">USB passthrough</p><h2 id="usbPassthroughChoiceTitle">Choose a passthrough method</h2></div><button type="button" id="closeUsbPassthroughChoice">×</button></div>
         <p class="install-modal-copy">Choose how the selected USB hardware should be presented to a virtual machine.</p>
         <div class="usb-passthrough-choices">
           <button type="button" id="navUsb"><i data-lucide="usb"></i><span><b>USB Passthrough Setup</b><small>Assign one compatible USB device through XCP-ng.</small></span><em>Individual device</em></button>
           <button type="button" id="wholeUsbController"><i data-lucide="server"></i><span><b>USB (Whole-Controller) PCI Passthrough</b><small>Move every port and device on one physical controller to a single VM.</small></span><em>Full USB 3.x</em></button>
         </div>
       </section>
     </div>
     <div id="deleteVmModal" class="modal-backdrop hidden">
       <section class="install-modal delete-vm-modal" role="dialog" aria-modal="true" aria-labelledby="deleteVmTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Permanent deletion</p><h2 id="deleteVmTitle">Delete a VM from XCP</h2></div><button type="button" id="closeDeleteVmModal">×</button></div>
         <p class="install-modal-copy">Select a VM from the live XCP-ng inventory. Deleting it permanently removes the VM and its virtual disks.</p>
         <div id="deleteVmList" class="delete-vm-list"><div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div></div>
         <label class="delete-confirm-name"><span>Type the selected VM name to confirm</span><input id="deleteVmConfirmName" autocomplete="off" disabled /></label>
         <div id="deleteVmResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelDeleteVm">Cancel</button><button type="button" class="btn danger" id="confirmDeleteVm" disabled>Delete VM permanently</button></div>
       </section>
     </div>

     <div id="removeVmSetupModal" class="modal-backdrop hidden">
       <section class="install-modal" role="dialog" aria-modal="true" aria-labelledby="removeVmSetupTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Unfinished VM setup</p><h2 id="removeVmSetupTitle">Remove this setup?</h2></div><button type="button" id="closeRemoveVmSetup">×</button></div>
         <p class="install-modal-copy" id="removeVmSetupCopy">This removes the unfinished setup tag from HyperBridge. It does not delete the virtual machine from XCP.</p>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelRemoveVmSetup">Keep setup</button><button type="button" class="btn danger" id="confirmRemoveVmSetup">Remove setup</button></div>
       </section>
     </div>
     <div id="hostPowerModal" class="modal-backdrop hidden">
       <section class="install-modal delete-vm-modal" role="dialog" aria-modal="true" aria-labelledby="hostPowerModalTitle">
         <div class="install-modal-head"><div><p class="eyebrow">Hypervisor power</p><h2 id="hostPowerModalTitle">Restart XCP?</h2></div><button type="button" id="closeHostPowerModal">×</button></div>
         <p id="hostPowerModalCopy" class="install-modal-copy">HyperBridge will shut down these running VMs before restarting the physical server.</p>
         <div id="hostPowerVmList" class="delete-vm-list"><div class="usb-loading"><span class="spinner"></span> Checking running VMs…</div></div>
         <label class="delete-confirm-name host-power-password"><span id="hostPowerPasswordLabel">XCP password</span><input id="hostPowerPassword" type="password" autocomplete="current-password" placeholder="Required to continue" /></label>
         <div id="hostPowerModalResult" class="notice hidden"></div>
         <div class="modal-actions"><button type="button" class="btn ghost" id="cancelHostPower">Cancel</button><button type="button" class="btn danger" id="confirmHostPower" disabled>Restart server</button></div>
       </section>
     </div>
   </div>`

createIcons({ icons: { Server, Box, Boxes, Settings, HardDrive, Usb, Cpu, MemoryStick, Network, Disc3, ShieldCheck, Rocket, FolderOpen, CheckCircle2, CircleAlert, LoaderCircle, Eye, EyeOff, ChevronDown, LayoutGrid, Monitor, MonitorCog, MonitorPlay, Users, Power, RotateCw, Trash2, Bone, CircuitBoard } })

let fingerprint = ''
let inventory = null
let gpuPassthroughEnabled = localStorage.getItem('xcpCoreGpuPassthrough') === 'enabled'
let selectedPlatform = localStorage.getItem('xcpCoreSelectedPlatform') || 'xcp'
let monitoredHostOnline = null
let hostMonitorBusy = false
let hostMonitorFailures = 0
let monitoredHostName = ''
let connectionAuthenticated = false
let reconnectFromServerChip = false
let lastHostRecoveryAttempt = 0
let pendingHostEvent = (() => { try { return JSON.parse(localStorage.getItem('xcpCorePendingHostEvent') || 'null') } catch { return null } })()

const $ = id => document.getElementById(id)
const value = id => $(id).value.trim()
const escapeHtml = text => String(text).replace(/[&<>'"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;',"'":'&#39;','"':'&quot;'}[c]))
function usbFailureMarkup(error, title = 'USB assignment failed') {
  const message = String(error)
  const incompatible = message.match(/connected at ([\d.]+) Mbps[\s\S]*physical controller is ([^\s]+) \(USB path ([^)]+)\)/i)
  if (!incompatible) return `<i data-lucide="circle-alert"></i><div><b>${escapeHtml(title)}</b><span>${escapeHtml(message)}</span></div>`
  const [, speed, controller, path] = incompatible
  const displaySpeed = Number(speed) >= 1000 ? `${Number(speed) / 1000} Gbps` : `${speed} Mbps`
  return `<i data-lucide="circle-alert"></i><div class="usb-error-copy"><b>Direct USB is not compatible with this device</b><p>The device is running at <strong>${escapeHtml(displaySpeed)}</strong>, while XCP-ng direct USB provides a USB 2/EHCI connection.</p><dl><div><dt>Controller</dt><dd>${escapeHtml(controller)}</dd></div><div><dt>USB path</dt><dd>${escapeHtml(path)}</dd></div></dl><p>Nothing was assigned or restarted. This controller stays with XCP so its ports can continue serving other VMs.</p></div>`
}

async function hydrateSavedConnection(force = false) {
  if (isRemoteComputerPlatform()) return false
  if (!force && $('password').value) return true
  try {
    const saved = await invoke('load_connection')
    if (!saved?.password) return false
    $('host').value = saved.host; $('port').value = saved.port; $('username').value = saved.username; $('password').value = saved.password; fingerprint = saved.expected_fingerprint || ''
    $('quickHost').value = saved.host; $('quickPort').value = saved.port; $('quickUsername').value = saved.username; $('quickPassword').value = saved.password
    return true
  } catch { return false }
}

function isHostAddressFailure(error) {
  return /connect(?:ion)?\s+(?:timed out|refused|failed|reset|unreachable)|calling connect|no route|network is unreachable|ssh command failed twice|without an error message/i.test(String(error))
}

async function recoverXcpAddress() {
  lastHostRecoveryAttempt = Date.now()
  $('serverChip').classList.add('connecting')
  $('headerStatus').textContent = 'Finding XCP…'
  $('headerHost').textContent = 'Scanning the local network for the saved server'
  const recovered = await invoke('recover_xcp_connection', { connection: connection() })
  const saved = recovered.connection
  $('host').value = saved.host; $('port').value = saved.port; $('username').value = saved.username; $('password').value = saved.password
  $('quickHost').value = saved.host; $('quickPort').value = saved.port; $('quickUsername').value = saved.username; $('quickPassword').value = saved.password
  fingerprint = recovered.response.fingerprint || saved.expected_fingerprint || ''
  await invoke('save_connection', { connection: connection() })
  return recovered
}

async function connectWithAddressRecovery() {
  try {
    return { response: await invoke('test_connection', { connection: connection(), platform: selectedPlatform }), recovered: false }
  } catch (error) {
    if (selectedPlatform !== 'xcp' || !isHostAddressFailure(error)) throw error
    const recovered = await recoverXcpAddress()
    return { response: recovered.response, recovered: recovered.addressChanged }
  }
}

function applyInventoryResponse(response) {
  fingerprint = response.fingerprint
  monitoredHostName = response.hostname || monitoredHostName
  inventory = response.inventory
  fillSelect('template', inventory.templates, 'windows 11')
  fillSelect('storage', inventory.storage, 'local')
  fillSelect('network', inventory.networks, 'pool-wide')
  refreshUserVmOptions()
}

function refreshInventoryVmUi() {
  let progressInventory = []
  try { progressInventory = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
  inventory?.vms?.forEach(vm => progressInventory.some(saved => saved.uuid === vm.uuid || saved.name === vm.name) ? registerVmProgress(vm) : registerVmTab(vm))
  updateVmCount()
  syncActiveVmSetupHeader()
}

async function ensureVmSetupInventory() {
  if (inventory?.templates?.length && inventory?.storage?.length && inventory?.networks?.length) return true
  const result = $('connectionResult')
  try {
    if (!(await hydrateSavedConnection())) throw new Error('HyperBridge is not connected. Enter the XCP credentials and select Test connection first.')
    $('serverChip').classList.add('connecting'); $('headerStatus').textContent = 'Loading XCP inventory…'; $('headerHost').textContent = value('host')
    const { response } = await connectWithAddressRecovery()
    applyInventoryResponse(response)
    const missing = []
    if (!inventory.templates.length) missing.push('OS templates')
    if (!inventory.storage.length) missing.push('storage repositories')
    if (!inventory.networks.length) missing.push('virtual networks')
    if (missing.length) throw new Error(`XCP connected, but returned no ${missing.join(', ')}.`)
    $('serverChip').classList.remove('connecting'); $('serverChip').classList.add('connected'); $('headerStatus').textContent = 'Connected'; $('headerHost').textContent = `${response.hostname || value('host')} · ${value('host')}`
    result.className = 'notice success'; result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>VM inventory loaded</b><span>${inventory.templates.length} templates · ${inventory.storage.length} storage repositories · ${inventory.networks.length} networks</span></div>`
    createIcons({ icons: { CheckCircle2 } })
    return true
  } catch (error) {
    $('serverChip').classList.remove('connected','connecting'); $('headerStatus').textContent = 'Not connected'; $('headerHost').textContent = 'Right-click to connect'
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>VM inventory could not be loaded</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
    return false
  }
}

function showStep(n) {
  $('setupModal').classList.toggle('connect-stage', n === 1)
  $('setupModal').classList.toggle('source-stage', n === 2)
  $('setupModal').classList.toggle('launch-stage', n === 3)
  document.querySelectorAll('.step-panel').forEach(p => p.classList.toggle('hidden', p.dataset.panel !== String(n)))
  document.querySelectorAll('.setup-stage-card').forEach(s => s.classList.toggle('active', Number(s.dataset.stage) === n))
  syncVmSetupChecklist(n)
  if (n === 3) syncDeployAcknowledgement()
}

function syncVmSetupChecklist(stage) {
  const tasks = [$('setupConnectTask'), $('setupConfigureTask'), $('setupReviewTask')]
  tasks.forEach((task, index) => {
    const taskStage = index + 1
    task.classList.toggle('done', taskStage < stage)
    task.classList.toggle('active', taskStage === stage)
    task.classList.toggle('needs-start', taskStage === 1 && stage === 1 && !connectionAuthenticated)
  })
  $('setupVmTask').classList.toggle('active', stage === 4)
  $('setupVmTask').classList.toggle('done', stage >= 5)
}

function syncDeployAcknowledgement() {
  localStorage.removeItem('hyperbridgeVmDeployAcknowledged')
  $('confirmDeploy').checked = false
  $('deploy').disabled = true
  $('reviewDeploymentResult').className = 'notice hidden'
  $('reviewDeploymentResult').innerHTML = ''
  $('reviewDeploymentStatus').classList.add('hidden')
}

async function openSetupStage(n, keepCurrentView = false) {
  if (!keepCurrentView) showTool('vm')
  $('setupModal').classList.remove('hidden')
  if (n >= 2 && !(await ensureVmSetupInventory())) n = 1
  showStep(n)
}

function showTool(tool) {
  $('fireTvView').classList.toggle('hidden', tool !== 'fire-tv')
  $('fireTvHome').classList.toggle('hidden', tool !== 'fire-tv-home')
  $('fireTvTabs').classList.toggle('hidden', !['fire-tv', 'fire-tv-home'].includes(tool))
  const pxeWorkbench = tool === 'pxe-workbench'
  const pxeDisplay = tool === 'pxe-display'
  $('pxeWorkbenchTabs').classList.toggle('hidden', !pxeWorkbench && !pxeDisplay)
  $('navPxeWorkbench').classList.toggle('active', pxeWorkbench || pxeDisplay)
  $('pxeWorkbenchDisplay').classList.toggle('hidden', !pxeDisplay)
  if (!pxeDisplay) closePxeDisplay()
  $('pxeServerView').classList.toggle('hidden', tool !== 'pxe-server' && !pxeWorkbench)
  $('pxeOmniRigLink').classList.toggle('hidden', tool !== 'pxe-server')
  $('pxeServerForm').classList.toggle('hidden', !pxeWorkbench)
  $('remoteComputerTabs').classList.toggle('hidden', tool !== 'individual')
  $('remoteComputerView').classList.toggle('hidden', tool !== 'individual')
  const vm = tool === 'vm', driver = tool === 'driver', bridge = tool === 'bridge-builder', omnirig = tool === 'omnirig', gpu = tool === 'gpu', usb = tool === 'usb-map', console = tool === 'dashboard', finish = tool === 'finish', remote = tool === 'remote', users = tool === 'users'
  if (!(finish || remote)) stopConsoleDisplayWatchdog()
  $('setupModal').classList.add('hidden'); $('progressPanel').classList.add('hidden'); $('bridgeBuilderView').classList.toggle('hidden', !bridge); $('omniRigView').classList.toggle('hidden', !omnirig); $('driverView').classList.toggle('hidden', !driver); $('gpuView').classList.toggle('hidden', !gpu); $('usbTopologyView').classList.toggle('hidden', !usb); $('consoleView').classList.toggle('hidden', !console); $('usersView').classList.toggle('hidden', !users); $('finishSetupView').classList.toggle('hidden', !(finish || remote))
  $('navVm').classList.toggle('active', vm || finish); $('navDriver').classList.toggle('active', driver); $('navOmniRig').classList.toggle('active', omnirig); $('navPcBridge').classList.toggle('active', bridge && currentBridgeKind === 'pc'); $('navLinuxBridge').classList.toggle('active', bridge && currentBridgeKind === 'linux'); $('navGpu').classList.toggle('active', gpu); $('navUsbMap').classList.toggle('active', usb); $('navUsers').classList.toggle('active', users); $('navVms').classList.toggle('active', console || remote)
  $('vmTabs').classList.toggle('hidden', isRemoteComputerPlatform() || !(console || remote))
  const selectedVmUuid = remote ? $('finishSetupView').dataset.uuid : $('consoleView').dataset.uuid
  document.querySelectorAll('.vm-tab').forEach(tab => tab.classList.toggle('active', (console || remote) && tab.dataset.uuid === selectedVmUuid))
  $('fireTvHomeTab').classList.toggle('active', tool === 'fire-tv-home')
  $('fireTvLayoutTab').classList.toggle('active', tool === 'fire-tv')
  $('pxeWorkbenchTab').classList.toggle('active', pxeWorkbench)
  $('pxeWorkbenchDisplayTab').classList.toggle('active', pxeDisplay)
  document.querySelector('.hero').classList.toggle('hidden', remote)
  const dashboardTarget = $('consoleView').dataset.uuid
  if ((!console && !finish) || (console && (dashboardTarget === 'all' || dashboardTarget === 'server'))) $('dashboardResourceMini').classList.add('hidden')
  $('dashboardVmActions').classList.toggle('hidden', !console || dashboardTarget !== 'server')
  $('dashboardPowerRow').classList.toggle('hidden', dashboardTarget !== 'server')
  $('navVm').classList.toggle('hidden', !console || !['server', 'all'].includes(dashboardTarget))
  document.querySelector('.hero h1').textContent = vm ? 'Build a virtual machine' : omnirig ? 'OmniRig' : bridge ? `${currentBridgeKind === 'pc' ? 'PC' : 'Linux'} Bridge` : users ? 'Users' : driver ? 'Restore full-speed networking' : usb ? 'Motherboard USB' : gpu ? 'GPU assignment' : finish ? `Set up ${$('finishVmName').textContent}` : remote ? `${$('finishVmName').textContent} Remote Desktop` : $('consoleVmName').textContent
  document.querySelector('.hero > div > p:last-child').textContent = vm ? 'Choose an installer on this computer, shape the hardware, and launch it directly on XCP-ng.' : omnirig ? 'Deploy complete Windows and Ubuntu development stacks from the HyperBridge workspace.' : bridge ? 'Build or export the guest-access utility into a folder you choose.' : users ? 'Create native guest accounts and apply each one to a specific virtual machine.' : driver ? 'Prepare your Ventoy recovery media and bring the RTL8126 interface online.' : usb ? 'See every detected USB device and which virtual machine owns it.' : gpu ? 'See and configure the virtual machine assigned to the NVIDIA GPU.' : finish ? 'Continue the Windows installation and go directly to the Windows login.' : remote ? 'Live keyboard, mouse, and display control.' : 'Monitor and control the XCP-ng environment directly from HyperBridge.'
  $('createdVmStrip').classList.toggle('hidden', bridge || omnirig || driver || usb || gpu || console || remote || users)
}

$('navVm').addEventListener('click', openPrimaryVmSetup)
$('navDriver').addEventListener('click', () => showTool('driver'))
function syncOmniRigTarget() {
  const uuid = contextVm?.uuid || $('consoleView').dataset.uuid || ''
  const vm = inventory?.vms?.find(item => item.uuid === uuid)
  $('omniRigLog').textContent = 'Select a development rig or add-on.'
  return vm
}
$('navOmniRig').addEventListener('click', () => { showTool('omnirig'); syncOmniRigTarget() })
$('pxeOmniRigLink').addEventListener('click', event => {
  event.preventDefault()
  $('navOmniRig').click()
})
let pxeServerPolling
let pxeServerChanging = false
let pxeDisplayRfb
let pxeDisplayAttempt = 0
const pxeWorkbenchAddress = $('pxeWorkbenchAddress')
pxeWorkbenchAddress.value = localStorage.getItem('hyperbridgeWorkbenchAddress') || ''
const pxeMacField = $('pxeServerForm').elements.namedItem('mac')
pxeMacField.value = localStorage.getItem('hyperbridgeWorkbenchMac') || ''
let pxeWorkbenchAdded = localStorage.getItem('hyperbridgeWorkbenchAdded') === 'true'
  || Boolean(pxeWorkbenchAddress.value || pxeMacField.value)
if (pxeWorkbenchAdded) localStorage.setItem('hyperbridgeWorkbenchAdded', 'true')
function updatePxeDisplayAddress() {
  const address = pxeWorkbenchAddress.value.trim()
  const valid = /^(?:\d{1,3}\.){3}\d{1,3}$/.test(address) && address.split('.').every(part => Number(part) <= 255)
  $('pxeWorkbenchDisplayTab').classList.toggle('hidden', !valid)
  if (valid) localStorage.setItem('hyperbridgeWorkbenchAddress', address)
  else localStorage.removeItem('hyperbridgeWorkbenchAddress')
}
pxeWorkbenchAddress.addEventListener('input', updatePxeDisplayAddress)
updatePxeDisplayAddress()

function closePxeDisplay() {
  pxeDisplayAttempt += 1
  pxeDisplayRfb?.disconnect()
  pxeDisplayRfb = undefined
  $('pxeDisplayPassword').value = ''
}

$('pxeWorkbenchDisplayTab').addEventListener('click', () => {
  showTool('pxe-display')
  document.querySelector('.hero h1').textContent = 'WorkBench'
  document.querySelector('.hero > div > p:last-child').textContent = ''
  $('pxeDisplayStatus').textContent = ''
})

$('pxeDisplayConnect').addEventListener('submit', async event => {
  event.preventDefault()
  const password = $('pxeDisplayPassword').value
  closePxeDisplay()
  const attempt = pxeDisplayAttempt
  const status = $('pxeDisplayStatus')
  status.textContent = 'Connecting to the OptiPlex display…'
  try {
    const { port } = await invoke('start_workbench_display', { host: pxeWorkbenchAddress.value.trim(), password })
    if (attempt !== pxeDisplayAttempt) return
    const viewer = new RFB($('pxeDisplayScreen'), `ws://127.0.0.1:${port}`)
    pxeDisplayRfb = viewer
    viewer.scaleViewport = true
    viewer.viewOnly = true
    viewer.addEventListener('connect', () => {
      if (attempt === pxeDisplayAttempt) status.textContent = 'Connected · View only'
    })
    viewer.addEventListener('disconnect', () => {
      if (attempt === pxeDisplayAttempt) status.textContent = 'Display disconnected. Check the Ubuntu password and that the WorkBench desktop is running.'
    })
  } catch (error) {
    if (attempt === pxeDisplayAttempt) status.textContent = String(error)
  }
})
$('discoverPxeClients').addEventListener('click', async event => {
  const button = event.currentTarget
  button.disabled = true
  $('pxeDiscoveredClients').classList.add('hidden')
  try {
    $('pxeServerStatus').textContent = 'Listening for up to 2 minutes. Select Onboard NIC (IPv4) from the OptiPlex F12 menu now.'
    const clients = await invoke('discover_pxe_clients')
    const select = $('pxeDiscoveredMac')
    select.replaceChildren(new Option('Select the OptiPlex MAC address', ''), ...clients.map(mac => new Option(mac, mac)))
    $('pxeDiscoveredClients').classList.toggle('hidden', !clients.length)
    $('pxeServerStatus').textContent = clients.length ? 'Select your OptiPlex by its wired MAC address.' : 'No UEFI PXE request received. Check the wired connection and Windows Firewall, then try again.'
  } catch (error) {
    $('pxeServerStatus').textContent = String(error)
  } finally {
    button.disabled = false
  }
})
$('pxeDiscoveredMac').addEventListener('change', event => {
  if (event.target.value) $('pxeServerForm').elements.namedItem('mac').value = event.target.value
})
async function monitorPxeServer() {
  clearTimeout(pxeServerPolling)
  if (pxeServerChanging) return
  try {
    const running = await invoke('pxe_server_running')
    $('startPxeServer').textContent = running ? 'Running Server' : 'Start Server'
    $('startPxeServer').disabled = running
    if (!$('discoverPxeClients').disabled) $('pxeServerStatus').textContent = running
      ? (await invoke('pxe_server_progress')) || 'Waiting for a PXE request from the OptiPlex.'
      : 'Server stopped.'
    if (running) {
      const mac = pxeMacField.value
      const address = await invoke('pxe_workbench_address', { mac })
      if (address && address !== pxeWorkbenchAddress.value) {
        pxeWorkbenchAddress.value = address
        updatePxeDisplayAddress()
      }
      pxeServerPolling = setTimeout(monitorPxeServer, 1500)
    }
  } catch (error) {
    $('pxeServerStatus').textContent = String(error)
  }
}
$('pxeNetworkPreset').addEventListener('change', async event => {
  $('pxeServerForm').elements.namedItem('address').value = event.target.value
  localStorage.setItem('hyperbridgePxeNetwork', event.target.value)
  await changePxeServer('switch')
})
const pxeNetworkRadios = [...$('pxeNetworkPreset').querySelectorAll('input')]
const pxeSavedNetwork = localStorage.getItem('hyperbridgePxeNetwork')
const pxeInitialNetwork = pxeNetworkRadios.find(radio => radio.value === pxeSavedNetwork) || pxeNetworkRadios[0]
pxeInitialNetwork.checked = true
$('pxeServerForm').elements.namedItem('address').value = pxeInitialNetwork.value
async function changePxeServer(action) {
  if (pxeServerChanging) return
  const form = $('pxeServerForm')
  const fields = Object.fromEntries(new FormData(form))
  delete fields.pxeNetwork
  const iso = $('pxeIso').value.trim()
  const archive = $('pxeArchive').value.trim()
  clearTimeout(pxeServerPolling)
  pxeServerChanging = true
  const controls = [$('startPxeServer'), $('stopPxeServer'), ...pxeNetworkRadios]
  controls.forEach(control => { control.disabled = true })
  try {
    const running = await invoke('pxe_server_running')
    if (action === 'switch' && !running) return
    if (action === 'stop') {
      await invoke('stop_pxe_server')
      return
    }
    if (!iso || !archive || !form.reportValidity()) {
      throw new Error('Fill in the installer and OptiPlex fields before starting the server.')
    }
    $('pxeServerStatus').textContent = action === 'switch'
      ? 'Restarting PXE server on the selected network…'
      : 'Checking server requirements and preparing installer…'
    if (action === 'switch') await invoke('stop_pxe_server')
    await invoke('prepare_and_start_pxe', { ...fields, iso, archive })
    localStorage.setItem('hyperbridgeWorkbenchMac', fields.mac)
  } catch (error) {
    pxeServerChanging = false
    await monitorPxeServer()
    clearTimeout(pxeServerPolling)
    $('pxeServerStatus').textContent = String(error)
    return
  } finally {
    controls.forEach(control => { control.disabled = false })
    if (pxeServerChanging) {
      pxeServerChanging = false
      await monitorPxeServer()
    } else {
      $('startPxeServer').disabled = $('startPxeServer').textContent === 'Running Server'
    }
  }
}
$('pxeServerForm').addEventListener('submit', event => {
  event.preventDefault()
  void changePxeServer('start')
})
$('stopPxeServer').addEventListener('click', () => void changePxeServer('stop'))
let pendingOmniRig = ''
let pendingOmniRigAction = 'install'
let selectedOmniRigVm = null
let omniRigActivity = []
let omniRigActivityStartedAt = 0
let omniRigRunActive = false
function renderOmniRigActivity() {
  $('omniRigLog').textContent = [...omniRigActivity].reverse().map(item => `[${String(item.seconds || 0).padStart(4, '0')}s] ${item.state === 'done' ? '✓' : item.state === 'failed' ? '✕' : '●'} ${item.text}`).join('\n')
  $('omniRigLog').scrollTop = 0
}
function setOmniRigActivity(text, state = 'active') {
  const active = omniRigActivity.find(item => item.state === 'active')
  if (active?.text === text) return
  if (active) active.state = 'done'
  omniRigActivity.push({ text, state, seconds: omniRigActivityStartedAt ? Math.floor((Date.now() - omniRigActivityStartedAt) / 1000) : 0 })
  renderOmniRigActivity()
}
function finishOmniRigActivity(text, failed = false) {
  const active = omniRigActivity.find(item => item.state === 'active')
  if (active) active.state = failed ? 'failed' : 'done'
  if (text) omniRigActivity.push({ text, state: failed ? 'failed' : 'done', seconds: omniRigActivityStartedAt ? Math.floor((Date.now() - omniRigActivityStartedAt) / 1000) : 0 })
  renderOmniRigActivity()
}
function readableOmniRigError(error) {
  const raw = String(error || '').trim()
  if (!/#<\s*CLIXML|<Objs\s+Version=/i.test(raw)) return raw
  const beforeXml = raw.split(/#<\s*CLIXML|<Objs\s+Version=/i)[0].trim().replace(/[:\s]+$/, '')
  return beforeXml && !/installation failed$/i.test(beforeXml)
    ? beforeXml
    : 'The Windows installer stopped. HyperBridge could not decode its legacy PowerShell response; the saved VM installer report will be used on the next attempt.'
}
listen('omnirig-activity', event => {
  if (!omniRigRunActive || !event.payload?.message) return
  setOmniRigActivity(event.payload.message)
})
function closeOmniRigVmChooser() {
  $('omniRigVmChooser').classList.add('hidden')
  $('omniRigConnection').classList.add('hidden')
  $('omniRigVmList').classList.remove('hidden')
  $('omniRigLiveStatus').classList.add('hidden')
  $('omniRigLiveStatus').classList.remove('running', 'stopped')
  $('omniRigLiveTitle').textContent = 'Rig installer is running'
  $('omniRigLiveStage').textContent = 'Preparing installation…'
  $('omniRigElapsed').textContent = '0:00'
  omniRigRunActive = false
}
$('closeOmniRigVmChooser').addEventListener('click', closeOmniRigVmChooser)
$('omniRigRigSelect').add(new Option('WorkBench On Omniplex D15U003', 'workbench-ubuntu'))
$('omniRigRigSelect').add(new Option(fireTvRigName, 'fire-tv-custom'))
const fireTvRig = document.createElement('article')
fireTvRig.className = 'hidden'
fireTvRig.dataset.omnirigCard = 'fire-tv-custom'
fireTvRig.innerHTML = `<h3>${fireTvRigName}</h3><p>YouTube, Netflix, Hulu, Discovery+, Disney Plus. Apply the built-in Projectivy preset over wireless ADB.</p><button type="button" class="btn primary">Open Eric's TV</button>`
$('omniRigRigPreview').append(fireTvRig)
fireTvRig.querySelector('button').addEventListener('click', () => {
  applySelectedPlatform('fire-tv')
  openVmDashboard({ uuid: 'fire-tv-layout' })
})
mountFireTvEditor()
$('fireTvHomeTab').addEventListener('click', () => openVmDashboard({ uuid: 'server' }))
$('fireTvLayoutTab').addEventListener('click', () => openVmDashboard({ uuid: 'fire-tv-layout' }))
for (const layout of fireTvLayouts) $('fireTvLayoutSelect').add(new Option(layout.title, layout.id))
$('fireTvLayoutSelect').addEventListener('change', event => {
  if (!fireTvLayouts.some(layout => layout.id === event.target.value)) return
  openVmDashboard({ uuid: 'fire-tv-layout' })
  event.target.value = ''
})
const omniRigPxeWorkbench = document.createElement('div')
omniRigPxeWorkbench.id = 'omniRigPxeWorkbench'
omniRigPxeWorkbench.dataset.omnirigCard = 'workbench-ubuntu'
omniRigPxeWorkbench.className = 'hidden'
omniRigPxeWorkbench.innerHTML = '<button type="button" class="btn primary" id="addPxeWorkbench">Add to Workspace</button>'
$('omniRigRigPreview').append(omniRigPxeWorkbench)
$('addPxeWorkbench').addEventListener('click', () => {
  pxeWorkbenchAdded = true
  localStorage.setItem('hyperbridgeWorkbenchAdded', 'true')
  if (selectedPlatform !== 'pxe') applySelectedPlatform('pxe')
  $('navPxeWorkbench').classList.remove('hidden')
})
$('omniRigRigSelect').addEventListener('change', event => {
  const selectedRig = event.target.value
  document.querySelectorAll('[data-omnirig-card]').forEach(card => card.classList.toggle('hidden', card.dataset.omnirigCard !== selectedRig))
  $('omniRigRigPreview').querySelector('.omnirig-preview-empty').classList.toggle('hidden', Boolean(selectedRig))
  showTool('omnirig')
})
$('omniRigAddonSelect').addEventListener('change', event => {
  const selectedAddon = event.target.value
  document.querySelectorAll('[data-omnirig-addon-card]').forEach(card => card.classList.toggle('hidden', card.dataset.omnirigAddonCard !== selectedAddon))
  $('omniRigAddonPreview').querySelector('.omnirig-preview-empty').classList.toggle('hidden', Boolean(selectedAddon))
})
document.querySelectorAll('[data-omnirig-rig],[data-omnirig-addon],[data-omnirig-uninstall]').forEach(button => button.addEventListener('click', () => {
  pendingOmniRig = button.dataset.omnirigRig || button.dataset.omnirigAddon || button.dataset.omnirigUninstall
  pendingOmniRigAction = button.dataset.omnirigUninstall ? 'uninstall' : 'install'
  const rig = pendingOmniRig === 'ubuntu' ? 'Ubuntu Rig' : pendingOmniRig === 'windows2' ? 'Windows Rig 2' : pendingOmniRig === 'windowsgguf' ? 'Qwen GGUF Windows' : pendingOmniRig === 'qwen27bq4km' ? 'Qwen Q4_K_M (27B) Windows' : pendingOmniRig === 'flux2klein4b' ? 'Flux 2 Klein (4B)' : pendingOmniRig === 'trellis2windows' ? 'Trellis 2 Windows' : pendingOmniRig === 'rigify' ? 'Rigify' : pendingOmniRig === 'kicadai' ? 'KiCad AI Rig (8B)' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Qwen GGUF Windows Addon' : 'Windows Rig'
  const vms = [...(inventory?.vms || [])].sort((left, right) => String(left.name || '').localeCompare(String(right.name || ''), undefined, { sensitivity: 'base', numeric: true }))
  document.querySelectorAll('[data-omnirig-rig],[data-omnirig-addon],[data-omnirig-uninstall]').forEach(item => item.closest('article').classList.toggle('selected', item.closest('article') === button.closest('article')))
  $('omniRigVmChooserTitle').textContent = `Select a VM to ${pendingOmniRigAction} ${rig}`
  $('omniRigVmList').classList.remove('hidden')
  $('omniRigConnection').classList.add('hidden')
  $('omniRigVmList').innerHTML = vms.length ? vms.map(vm => `<button type="button" data-omnirig-vm="${escapeHtml(vm.uuid)}"><i data-lucide="monitor"></i><span><b>${escapeHtml(vm.name)}</b><small>${escapeHtml(vm.powerState || 'Unknown state')}${vm.address ? ` · ${escapeHtml(vm.address)}` : ''}</small></span></button>`).join('') : '<div class="usb-empty">No VMs are available from the selected HyperBridge server.</div>'
  $('omniRigVmChooser').classList.remove('hidden')
  $('omniRigVmList').querySelectorAll('[data-omnirig-vm]').forEach(option => option.addEventListener('click', async () => {
    const vm = vms.find(item => item.uuid === option.dataset.omnirigVm)
    if (!vm) return
    selectedOmniRigVm = vm
    let secureSaved = null
    try { secureSaved = await invoke('load_omnirig_guest', { vmUuid: vm.uuid }) } catch (error) { console.warn('Could not load saved OmniRig credentials', error) }
    if (pendingOmniRig === 'ubuntu') {
      const saved = secureSaved || JSON.parse(localStorage.getItem(`hyperbridge-omnirig-${vm.uuid}`) || '{}')
      const knownUbuntu = /ubuntu/i.test(vm.name || '')
      $('omniRigHost').value = vm.address || saved.host || (knownUbuntu ? '192.0.2.88' : '')
      $('omniRigPort').value = saved.port || 22
      $('omniRigUsername').value = saved.username || (knownUbuntu ? 'jon' : '')
      $('omniRigUsername').placeholder = 'Ubuntu username'
      $('omniRigPassword').value = saved.password || ''
      $('omniRigConnectionKind').textContent = 'Ubuntu SSH connection'
      $('omniRigUsernameLabel').textContent = 'Ubuntu username'
      $('omniRigPasswordLabel').textContent = 'Password (only if key/sudo requires it)'
      $('omniRigConnectionTitle').textContent = `Install Ubuntu Rig on ${vm.name}`
      $('omniRigVmChooserTitle').textContent = `Configure Ubuntu Rig for ${vm.name}`
      $('installOmniRig').textContent = 'Install Ubuntu Rig'
      $('omniRigInstallHint').textContent = 'The VM must be on and Linux Bridge must have enabled SSH.'
      $('omniRigVmList').classList.add('hidden')
      $('omniRigConnection').classList.remove('hidden')
      omniRigActivity = [{ text: `${vm.name} selected`, state: 'done' }, { text: 'Confirm the Ubuntu connection and start installation', state: 'active' }]
      renderOmniRigActivity()
    } else if (['windows2', 'windowsgguf', 'qwen27bq4km', 'flux2klein4b', 'trellis2windows', 'rigify', 'kicadai', 'qwen-gguf-windows-addon'].includes(pendingOmniRig) || (pendingOmniRig === 'windows' && pendingOmniRigAction === 'uninstall')) {
      const saved = secureSaved || JSON.parse(localStorage.getItem(`hyperbridge-omnirig-${vm.uuid}`) || '{}')
      $('omniRigHost').value = vm.address || saved.host || ''
      $('omniRigPort').value = saved.port || 22
      $('omniRigUsername').value = secureSaved?.username || ''
      $('omniRigUsername').placeholder = 'Windows username'
      $('omniRigPassword').value = secureSaved?.password || ''
      $('omniRigConnectionKind').textContent = 'Windows OpenSSH connection'
      $('omniRigUsernameLabel').textContent = 'Windows username'
      $('omniRigPasswordLabel').textContent = 'Password (only if SSH requires it)'
      const gguf = pendingOmniRig === 'windowsgguf', qwen27 = pendingOmniRig === 'qwen27bq4km', flux = pendingOmniRig === 'flux2klein4b', trellis = pendingOmniRig === 'trellis2windows', rigify = pendingOmniRig === 'rigify', kicad = pendingOmniRig === 'kicadai', addon = pendingOmniRig === 'qwen-gguf-windows-addon'
      const product = addon ? 'Qwen GGUF Windows Addon' : gguf ? 'Qwen GGUF Windows' : qwen27 ? 'Qwen Q4_K_M (27B) Windows' : flux ? 'Flux 2 Klein (4B)' : trellis ? 'Trellis 2 Windows' : rigify ? 'Rigify' : kicad ? 'KiCad AI Rig (8B)' : pendingOmniRig === 'windows' ? 'Windows Rig' : 'Qwen-Image 2.1'
      $('omniRigConnectionTitle').textContent = `Install ${product} on ${vm.name}`
      $('omniRigVmChooserTitle').textContent = `Configure ${product} for ${vm.name}`
      $('installOmniRig').textContent = `Install ${product}`
      $('omniRigInstallHint').textContent = addon ? 'Qwen GGUF Windows must already be installed. Tailscale sign-in may be required once.' : `Windows OpenSSH must be enabled. At least ${trellis ? '80' : flux ? '45' : (gguf || qwen27) ? '40' : kicad ? '20' : rigify ? '10' : '50'} GB free disk space is required.`
      $('omniRigVmList').classList.add('hidden')
      $('omniRigConnection').classList.remove('hidden')
      omniRigActivity = [{ text: `${vm.name} selected`, state: 'done' }, { text: `Confirm the Windows connection and install ${product}`, state: 'active' }]
      renderOmniRigActivity()
    } else {
      $('omniRigConnection').classList.add('hidden')
      $('omniRigLog').textContent = `Windows Rig is not connected yet. Ubuntu Rig is fully integrated first.`
    }
    if (pendingOmniRigAction === 'uninstall') {
      $('omniRigConnectionTitle').textContent = `Uninstall ${rig} from ${vm.name}`
      $('omniRigVmChooserTitle').textContent = `Confirm ${rig} removal from ${vm.name}`
      $('installOmniRig').textContent = `Uninstall ${rig}`
      $('omniRigInstallHint').textContent = 'Generated pictures and shared infrastructure are preserved.'
      omniRigActivity = [{ text: `${vm.name} selected`, state: 'done' }, { text: `Confirm removal of ${rig}`, state: 'active' }]
      renderOmniRigActivity()
    }
    if (!['ubuntu', 'windows2', 'windowsgguf', 'qwen27bq4km', 'flux2klein4b', 'trellis2windows', 'rigify', 'kicadai', 'qwen-gguf-windows-addon'].includes(pendingOmniRig) && !(pendingOmniRig === 'windows' && pendingOmniRigAction === 'uninstall')) closeOmniRigVmChooser()
  }))
  createIcons({ icons: { Monitor } })
}))
$('installOmniRig').addEventListener('click', async () => {
  if (!selectedOmniRigVm || (!['ubuntu', 'windows2', 'windowsgguf', 'qwen27bq4km', 'flux2klein4b', 'trellis2windows', 'rigify', 'kicadai', 'qwen-gguf-windows-addon'].includes(pendingOmniRig) && !(pendingOmniRig === 'windows' && pendingOmniRigAction === 'uninstall'))) return
  const guest = { host: $('omniRigHost').value.trim(), port: Number($('omniRigPort').value || 22), username: $('omniRigUsername').value.trim(), password: $('omniRigPassword').value }
  if (!guest.host || !guest.username) { $('omniRigLog').textContent = 'Enter the VM address and guest username.'; return }
  localStorage.setItem(`hyperbridge-omnirig-${selectedOmniRigVm.uuid}`, JSON.stringify({ host: guest.host, port: guest.port, username: guest.username }))
  try { await invoke('save_omnirig_guest', { vmUuid: selectedOmniRigVm.uuid, guest }) }
  catch (error) { $('omniRigLog').textContent = `Could not securely save this VM's credentials: ${String(error)}`; return }
  const button = $('installOmniRig')
  if (pendingOmniRigAction === 'uninstall') {
    const names = { windows: 'Windows Rig', windows2: 'Windows Rig 2', windowsgguf: 'Qwen GGUF Windows', qwen27bq4km: 'Qwen Q4_K_M (27B) Windows', flux2klein4b: 'Flux 2 Klein (4B)', trellis2windows: 'Trellis 2 Windows', rigify: 'Rigify', kicadai: 'KiCad AI Rig (8B)', ubuntu: 'Ubuntu Rig', 'qwen-gguf-windows-addon': 'Qwen GGUF Windows Addon' }
    const name = names[pendingOmniRig] || pendingOmniRig
    if (!window.confirm(`Uninstall ${name} from ${selectedOmniRigVm.name}? HyperBridge will preserve generated pictures and shared infrastructure.`)) return
    button.disabled = true
    $('closeOmniRigVmChooser').disabled = true
    button.textContent = `Uninstalling ${name}…`
    omniRigActivity = []
    omniRigActivityStartedAt = Date.now()
    omniRigRunActive = true
    setOmniRigActivity(`Removing ${name} from ${selectedOmniRigVm.name}`)
    try {
      const result = await invoke('uninstall_omnirig_component', { guest, component: pendingOmniRig })
      finishOmniRigActivity(result)
      $('omniRigLiveStatus').classList.remove('running', 'stopped')
      $('omniRigAddonAccess').classList.add('hidden')
      button.textContent = 'Uninstalled successfully'
      setTimeout(closeOmniRigVmChooser, 1200)
    } catch (error) {
      finishOmniRigActivity(`Uninstall stopped: ${String(error)}`, true)
      button.textContent = 'Try uninstall again'
    } finally {
      omniRigRunActive = false
      button.disabled = false
      $('closeOmniRigVmChooser').disabled = false
    }
    return
  }
  button.disabled = true
  $('closeOmniRigVmChooser').disabled = true
  button.textContent = pendingOmniRig === 'windows2' ? 'Installing Qwen runtime…' : pendingOmniRig === 'windowsgguf' ? 'Installing Qwen GGUF runtime…' : pendingOmniRig === 'qwen27bq4km' ? 'Installing Qwen 27B runtime…' : pendingOmniRig === 'flux2klein4b' ? 'Installing Flux 2 Klein…' : pendingOmniRig === 'trellis2windows' ? 'Installing Trellis 2 runtime…' : pendingOmniRig === 'rigify' ? 'Installing Blender and Rigify…' : pendingOmniRig === 'kicadai' ? 'Installing KiCad AI tools…' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Installing phone add-on…' : 'Installing…'
  $('omniRigLiveStatus').classList.remove('hidden', 'stopped')
  $('omniRigLiveStatus').classList.add('running')
  $('omniRigLiveTitle').textContent = pendingOmniRig === 'windows2' ? 'Qwen-Image installer is running' : pendingOmniRig === 'windowsgguf' ? 'Qwen GGUF installer is running' : pendingOmniRig === 'qwen27bq4km' ? 'Qwen Q4_K_M (27B) installer is running' : pendingOmniRig === 'flux2klein4b' ? 'Flux 2 Klein installer is running' : pendingOmniRig === 'trellis2windows' ? 'Trellis 2 installer is running' : pendingOmniRig === 'rigify' ? 'Rigify installer is running' : pendingOmniRig === 'kicadai' ? 'KiCad AI Rig (8B) installer is running' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Qwen phone add-on installer is running' : 'Ubuntu Rig installer is running'
  $('omniRigLiveStage').textContent = pendingOmniRig === 'windows2' ? 'Connecting and transferring the Qwen-Image installer…' : pendingOmniRig === 'windowsgguf' ? 'Connecting and transferring the GGUF installer…' : pendingOmniRig === 'qwen27bq4km' ? 'Connecting and transferring the Qwen 27B installer…' : pendingOmniRig === 'flux2klein4b' ? 'Connecting and transferring the Flux installer…' : pendingOmniRig === 'trellis2windows' ? 'Connecting and transferring the Trellis 2 installer…' : pendingOmniRig === 'rigify' ? 'Connecting and transferring the guided Blender workflow…' : pendingOmniRig === 'kicadai' ? 'Connecting and transferring the KiCad engineering workspace…' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Installing the PWA service and configuring Tailscale…' : 'Connecting and transferring the Ubuntu Rig package…'
  omniRigActivity = []
  omniRigActivityStartedAt = Date.now()
  omniRigRunActive = true
  setOmniRigActivity(`Connecting to ${guest.username}@${guest.host}`)
  const startedAt = Date.now()
  const updateElapsed = () => { const seconds = Math.floor((Date.now() - startedAt) / 1000); $('omniRigElapsed').textContent = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}` }
  updateElapsed()
  const statusTimer = setInterval(async () => {
    updateElapsed()
    if (['windows2', 'windowsgguf', 'qwen27bq4km', 'flux2klein4b', 'trellis2windows', 'rigify', 'kicadai', 'qwen-gguf-windows-addon'].includes(pendingOmniRig)) {
      $('omniRigLiveStage').textContent = pendingOmniRig === 'windowsgguf' ? 'Installing the GGUF image runtime…' : pendingOmniRig === 'qwen27bq4km' ? 'Downloading Qwen3.8-27B Q4_K_M and configuring automatic CUDA fitting…' : pendingOmniRig === 'flux2klein4b' ? 'Installing CUDA PyTorch and downloading the official Flux 2 Klein model…' : pendingOmniRig === 'trellis2windows' ? 'Installing the optimized CUDA image-to-3D runtime and models…' : pendingOmniRig === 'rigify' ? 'Installing Blender and configuring the Rigify GLB workspace…' : pendingOmniRig === 'kicadai' ? 'Installing KiCad, SKiDL, Ollama, and the local engineering model…' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Configuring the Android PWA and private Tailscale route…' : 'Installing Python, CUDA PyTorch, and Qwen-Image dependencies…'
      return
    }
    try {
      const stage = await invoke('ubuntu_rig_status', { guest })
      $('omniRigLiveStage').textContent = stage
      setOmniRigActivity(stage)
    } catch {
      $('omniRigLiveStage').textContent = 'Installer is running · waiting for the next status update…'
      setOmniRigActivity('Waiting for the next status update')
    }
  }, 1000)
  try {
    const command = pendingOmniRig === 'windows2' ? 'install_windows_qwen_image' : pendingOmniRig === 'windowsgguf' ? 'install_windows_qwen_gguf' : pendingOmniRig === 'qwen27bq4km' ? 'install_windows_qwen_27b_q4km' : pendingOmniRig === 'flux2klein4b' ? 'install_windows_flux2_klein4b' : pendingOmniRig === 'trellis2windows' ? 'install_windows_trellis2' : pendingOmniRig === 'rigify' ? 'install_windows_rigify' : pendingOmniRig === 'kicadai' ? 'install_windows_kicad_ai' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'install_qwen_gguf_windows_addon' : 'install_ubuntu_rig'
    const result = await invoke(command, { guest })
    clearInterval(statusTimer)
    updateElapsed()
    const resultMessage = typeof result === 'string' ? result : result.message
    $('omniRigLiveStage').textContent = pendingOmniRig === 'windows2' ? 'Qwen-Image 2.1 installation complete' : pendingOmniRig === 'windowsgguf' ? 'Qwen GGUF Windows installation complete' : pendingOmniRig === 'qwen27bq4km' ? 'Qwen Q4_K_M (27B) Windows installation complete' : pendingOmniRig === 'flux2klein4b' ? 'Flux 2 Klein (4B) installation complete' : pendingOmniRig === 'trellis2windows' ? 'Trellis 2 Windows installation complete' : pendingOmniRig === 'rigify' ? 'Rigify installation complete' : pendingOmniRig === 'kicadai' ? 'KiCad AI Rig (8B) installation complete' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Qwen GGUF Windows Addon setup complete' : 'Ubuntu Rig installation complete'
    finishOmniRigActivity(resultMessage || 'Installation completed successfully')
    const addonLink = result?.url || result?.authUrl
    if (addonLink) {
      $('omniRigAddonQr').src = await QRCode.toDataURL(addonLink, { width: 240, margin: 1, color: { dark: '#07111fff', light: '#ffffffff' } })
      $('omniRigAddonLink').href = addonLink
      $('omniRigAddonLink').textContent = result.url ? result.url.replace(/\?key=.*/, '') : 'Sign in to Tailscale'
      $('omniRigAddonAccess').querySelector('b').textContent = result.url ? 'Install on Android' : 'Authorize this VM in Tailscale'
      $('omniRigAddonAccess').querySelector('small').textContent = result.url ? 'Connect Android to the same Tailscale network, scan this code, then choose Install app.' : 'Scan or open this code once, authorize the Windows VM, then run the add-on installer again.'
      $('omniRigAddonAccess').classList.remove('hidden')
    }
    if (result?.authUrl) {
      finishOmniRigActivity('Complete the Tailscale authorization shown on the add-on card, then run this installer again.', true)
      $('omniRigLiveStage').textContent = 'Waiting for one-time Tailscale authorization'
      button.textContent = 'Run again after authorization'
    } else {
      button.textContent = 'Installed successfully'
      setTimeout(closeOmniRigVmChooser, 1800)
    }
  } catch (error) {
    clearInterval(statusTimer)
    updateElapsed()
    const rawMessage = readableOmniRigError(error)
    const isWindowsSshFailure = ['windows2', 'windowsgguf', 'qwen27bq4km', 'flux2klein4b', 'trellis2windows', 'rigify', 'kicadai', 'qwen-gguf-windows-addon'].includes(pendingOmniRig) && /ssh|port 22|timed out|connection refused|did not answer|openssh/i.test(rawMessage)
    const message = isWindowsSshFailure
      ? `Run PC Bridge inside ${selectedOmniRigVm?.name || 'the selected Windows VM'} and choose Enable SSH, then try the installation again. ${rawMessage}`
      : rawMessage
    $('omniRigLiveStatus').classList.remove('running')
    $('omniRigLiveStatus').classList.add('stopped')
    $('omniRigLiveTitle').textContent = pendingOmniRig === 'windows2' ? 'Windows Rig 2 installation stopped' : pendingOmniRig === 'windowsgguf' ? 'Qwen GGUF Windows installation stopped' : pendingOmniRig === 'qwen27bq4km' ? 'Qwen Q4_K_M (27B) Windows installation stopped' : pendingOmniRig === 'flux2klein4b' ? 'Flux 2 Klein (4B) installation stopped' : pendingOmniRig === 'trellis2windows' ? 'Trellis 2 Windows installation stopped' : pendingOmniRig === 'rigify' ? 'Rigify installation stopped' : pendingOmniRig === 'kicadai' ? 'KiCad AI Rig (8B) installation stopped' : pendingOmniRig === 'qwen-gguf-windows-addon' ? 'Qwen GGUF Windows Addon installation stopped' : 'Ubuntu Rig installation stopped'
    $('omniRigLiveStage').textContent = message
    finishOmniRigActivity(`Installation stopped: ${message}`, true)
    button.textContent = 'Try installation again'
  } finally {
    omniRigRunActive = false
    button.disabled = false
    $('closeOmniRigVmChooser').disabled = false
  }
})
$('installInferenceBenchmark').addEventListener('click', async () => {
  const vm = selectedOmniRigVm || inventory?.vms?.find(item => /ubuntu/i.test(item.name || ''))
  if (!vm) { $('omniRigLog').textContent = '● No Ubuntu VM is available on the selected HyperBridge server.'; return }
  const saved = JSON.parse(localStorage.getItem(`hyperbridge-omnirig-${vm.uuid}`) || '{}')
  const guest = { host: vm.address || saved.host || '192.0.2.88', port: Number(saved.port || 22), username: saved.username || 'jon', password: '' }
  const button = $('installInferenceBenchmark')
  button.disabled = true
  button.textContent = 'Installing…'
  omniRigActivity = [{ text: `Connecting to ${guest.username}@${guest.host}`, state: 'active' }]
  renderOmniRigActivity()
  try {
    const result = await invoke('install_inference_benchmark', { guest })
    finishOmniRigActivity(result)
    button.textContent = 'Installed'
  } catch (error) {
    finishOmniRigActivity(`Benchmark installation failed: ${String(error)}`, true)
    button.textContent = 'Try Benchmark Install Again'
  } finally {
    button.disabled = false
  }
})
async function installWindowsInferenceBenchmark(button) {
  const vm = inventory?.vms?.find(item => /windows/i.test(item.name || '')) || selectedOmniRigVm
  if (!vm) { $('omniRigLog').textContent = '● No Windows VM is available on the selected HyperBridge server.'; return }
  const saved = JSON.parse(localStorage.getItem(`hyperbridge-omnirig-${vm.uuid}`) || '{}')
  const guest = { host: vm.address || saved.host || '192.0.2.31', port: Number(saved.port || 22), username: saved.username || 'AI2', password: '' }
  button.disabled = true
  button.textContent = 'Installing…'
  omniRigActivity = [{ text: `Connecting to ${guest.username}@${guest.host}`, state: 'active' }]
  renderOmniRigActivity()
  try {
    const result = await invoke('install_windows_inference_benchmark', { guest })
    finishOmniRigActivity(result)
    button.textContent = 'Installed'
  } catch (error) {
    finishOmniRigActivity(`Windows benchmark installation failed: ${String(error)}`, true)
    button.textContent = 'Try Benchmark Install Again'
  } finally {
    button.disabled = false
  }
}
$('installWindowsInferenceBenchmark').addEventListener('click', event => installWindowsInferenceBenchmark(event.currentTarget))
$('installWindows2InferenceBenchmark').addEventListener('click', event => installWindowsInferenceBenchmark(event.currentTarget))
let currentBridgeKind = 'pc'
const bridgeCopy = {
  pc: { title: 'PC Bridge', icon: 'monitor', description: 'A small Windows utility for preparing a guest PC for secure access from another trusted computer.', purpose: 'It configures encrypted SMB file sharing and Windows OpenSSH, limited to the private network and trusted computer you select.', hint: 'PC Bridge 1.0.7 is integrated into HyperBridge and automatically carries this computer’s LAN IPv4 address.', steps: ['Export the integrated executable and configuration file, then copy both to the Windows VM.', 'Open PC Bridge; the trusted computer LAN IPv4 address is filled automatically.', 'Select the Windows account and private network, then run Set up SMB and Enable SSH.'] },
  linux: { title: 'Linux Bridge', icon: 'cloud', description: 'A portable Linux setup bundle for preparing an Ubuntu or other Linux guest for trusted remote access.', purpose: 'It installs and configures the Linux SSH service and provides a desktop launcher so the guest can be prepared without retyping commands.', hint: 'Linux Bridge is integrated into HyperBridge and exports as a complete setup folder.', steps: ['Export the integrated Linux Bridge folder and copy it into the Linux VM.', 'The setup script is named lb.sh.', 'Open the folder and double-click Run Linux Bridge Setup.desktop, or run: sudo bash ./lb.sh', 'Follow the prompts to enable SSH for the trusted computer, then test the connection from HyperBridge.'] }
}

function openBridgeBuilder(kind) {
  currentBridgeKind = kind
  const copy = bridgeCopy[kind]
  $('bridgeBuilderTitle').textContent = copy.title
  $('bridgeBuilderDescription').textContent = copy.description
  $('bridgeBuilderPurpose').textContent = copy.purpose
  $('bridgeBuilderOutputHint').textContent = copy.hint
  $('bridgeBuilderInstructions').innerHTML = copy.steps.map(step => `<li>${escapeHtml(step)}</li>`).join('')
  $('bridgeBuilderIcon').src = kind === 'pc' ? '/pc-bridge-icon-master.png' : '/linux-bridge-icon.png'
  $('bridgeBuilderIcon').alt = `${copy.title} logo`
  $('bridgeBuilderResult').className = 'notice hidden'
  showTool('bridge-builder')
  createIcons({ icons: { Monitor, Cloud } })
}

async function buildBridgeArtifact() {
  const copy = bridgeCopy[currentBridgeKind]
  const destination = await open({ directory: true, multiple: false, title: `Choose where to create ${copy.title}` })
  if (!destination) return
  const button = $('buildBridgeArtifact'), result = $('bridgeBuilderResult')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Creating…'
  result.className = 'notice'; result.innerHTML = `<span class="spinner"></span><div><b>Exporting ${copy.title}</b><span>Writing the integrated guest utility to the selected folder…</span></div>`
  try {
    const created = await invoke('build_bridge_artifact', { kind: currentBridgeKind, outputDir: destination, trustedComputerTarget: value('host') })
    result.className = 'notice success'; result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>${copy.title} created</b><span>${escapeHtml(created)}</span></div>`
    createIcons({ icons: { CheckCircle2 } })
  } catch (error) {
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>${copy.title} could not be created</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  } finally { button.disabled = false; button.innerHTML = '<i data-lucide="folder-open"></i> Choose folder & create'; createIcons({ icons: { FolderOpen } }) }
}

$('navPcBridge').addEventListener('click', () => openBridgeBuilder('pc'))
$('navLinuxBridge').addEventListener('click', () => openBridgeBuilder('linux'))
$('buildBridgeArtifact').addEventListener('click', buildBridgeArtifact)
let selectedTopologyUsb = null
let topologyUsbDevices = []
let usbControllerInventory = []
// These physical controller labels are part of HyperBridge's saved motherboard
// map. Never derive their numbers from discovery or device-enumeration order.
const primaryUsbControllerOrder = [
  '0000:10:00.0',
  '0000:12:00.0',
  '0000:76:00.0',
  '0000:77:00.0',
  '0000:78:00.3',
  '0000:78:00.4',
  '0000:79:00.0'
]
let liveListenedController = null
function rearUsbControllerOwner(pciId) {
  const controller = usbControllerInventory.find(item => item.pci_id === pciId)
  if (!controller) return 'Checking assignment…'
  if (controller.owner) return controller.owner === 'XCP' ? platformName() : controller.owner
  if (controller.driver && controller.driver !== 'pciback') return platformName()
  if (/reserved from host/i.test(controller.attachment_status || '')) return 'Reserved · no VM'
  return 'Not assigned'
}
const refreshUsbRearMap = mountUsbRearMap($('usbRearMap'), {
  controllers: primaryUsbControllerOrder,
  host: () => `${selectedPlatform}:${value('host').trim().toLowerCase()}`,
  controllerOwner: rearUsbControllerOwner,
  selectController: (controller, portId) => {
    const portLabel = portId ? `USB-${portId.startsWith('a') ? 'A' : 'C'} ${portId.slice(1)}` : ''
    selectedTopologyUsb = controller
      ? { controller, portId, portLabel, is_controller: true, name: `Controller ${primaryUsbControllerOrder.indexOf(controller) + 1}` }
      : null
    if (selectedTopologyUsb) queueMicrotask(() => openWholeUsbController())
  }
})
const refreshUsbRearModalMap = mountUsbRearMap($('usbRearMapModal'), {
  controllers: primaryUsbControllerOrder,
  host: () => `${selectedPlatform}:${value('host').trim().toLowerCase()}`,
  controllerOwner: rearUsbControllerOwner,
  selectController: () => {},
  detectedController: () => liveListenedController,
  autoAssignDetected: true,
  showTransferActions: false,
  onAutoAssigned: (portId, controller, number) => {
    const type = portId.startsWith('a') ? 'USB-A' : 'USB-C'
    const portNumber = portId.slice(1)
    const output = $('usbListenerOutput')
    output.className = 'usb-listener-output connected'
    output.innerHTML = `<i data-lucide="check-circle-2"></i><div><small>PHYSICAL PORT SAVED</small><b>${type} ${portNumber} · Controller ${number}</b><span>${escapeHtml(controller)} was detected live and assigned to this receptacle.</span></div>`
    createIcons({ icons: { CheckCircle2 } })
    refreshUsbRearMap()
  },
  onAutoAssignUnavailable: () => {
    const output = $('usbListenerOutput')
    output.className = 'usb-listener-output disconnected'
    output.innerHTML = '<i data-lucide="circle-alert"></i><div><small>START LISTENING FIRST</small><b>No live controller has been detected</b><span>Choose the Buffalo or another USB, press Listen, then click its physical receptacle.</span></div>'
    createIcons({ icons: { CircleAlert } })
  }
})
function orderUsbControllers(controllers) {
  return [...controllers].sort((left, right) => {
    const leftPinned = primaryUsbControllerOrder.indexOf(left.pci_id)
    const rightPinned = primaryUsbControllerOrder.indexOf(right.pci_id)
    if (leftPinned !== -1 || rightPinned !== -1) {
      if (leftPinned === -1) return 1
      if (rightPinned === -1) return -1
      return leftPinned - rightPinned
    }
    return String(left.pci_id).localeCompare(String(right.pci_id), undefined, { numeric: true })
  })
}
function hyperBridgeControllerNumber(pciId) {
  const pinned = primaryUsbControllerOrder.indexOf(pciId)
  if (pinned !== -1) return pinned + 1
  const index = orderUsbControllers(usbControllerInventory).findIndex(controller => controller.pci_id === pciId)
  return index === -1 ? null : index + 1
}
async function loadUsbTopology(preservePusb = '', preserveResult = false) {
  refreshUsbRearMap()
  refreshUsbRearModalMap()
  const result = $('usbTopologyResult'), refresh = $('refreshUsbTopology')
  selectedTopologyUsb = null
  refresh.disabled = true; refresh.innerHTML = '<span class="spinner"></span> Scanning'
  if (!preserveResult) result.className = 'notice hidden'
  try {
    if (selectedPlatform !== 'xcp') throw new Error(`USB topology is not connected for ${platformName()} yet.`)
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP before scanning USB assignments.')
    usbControllerInventory = orderUsbControllers(await invoke('list_usb_controllers', { connection: connection() }))
    refreshUsbRearMap()
    refreshUsbRearModalMap()
  } catch (error) {
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Could not read USB assignments</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  } finally {
    refresh.disabled = false; refresh.innerHTML = '<i data-lucide="rotate-cw"></i> Refresh'; createIcons({ icons: { RotateCw } })
  }
}
$('navUsbMap').addEventListener('click', () => { showTool('usb-map'); loadUsbTopology() })
$('refreshUsbTopology').addEventListener('click', () => loadUsbTopology('', true))
let usbListenerTimer = null
let usbListenerBusy = false
let listenedUsb = null
function stopUsbListener() {
  if (usbListenerTimer) clearInterval(usbListenerTimer)
  usbListenerTimer = null; usbListenerBusy = false
  liveListenedController = null
  refreshUsbRearModalMap()
  $('toggleUsbListener').innerHTML = '<i data-lucide="radio"></i> Listen'
  createIcons({ icons: { Radio } })
}
function usbListenIdentity(device) { return device.identity }
async function refreshUsbListenerDevices() {
  const select = $('usbListenDevice'), button = $('refreshUsbListenerDevices'), previous = select.value
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Scanning'
  try {
    const allDevices = await invoke('list_live_usb_devices', { connection: connection() })
    const internalPattern = /\bhub\b|asm107|dynamic dashboard|mystic light|usb audio|0489:e10a|foxconn|hon hai|micro[- ]?star/i
    const devices = allDevices.map(device => ({
      ...device,
      likelyInternal: internalPattern.test(`${device.product} ${device.vendor} ${device.description || ''}`)
    }))
    const internalCount = devices.filter(device => device.likelyInternal).length
    select.innerHTML = `<option value="">Choose a USB device (${devices.length} detected${internalCount ? ` · ${internalCount} likely internal` : ''})</option>${devices.map(device => {
      const name = device.product || device.vendor || device.serial || device.identity || 'USB device'
      const number = hyperBridgeControllerNumber(device.controller)
      const location = number ? `Controller ${number}` : (device.controller || 'Controller unknown')
      const kind = device.likelyInternal ? ' · likely motherboard/internal' : ''
      return `<option value="${escapeHtml(usbListenIdentity(device))}" data-name="${escapeHtml(name)}">${escapeHtml(location)} · ${escapeHtml(name)}${device.serial ? ` · ${escapeHtml(device.serial)}` : ''}${kind}</option>`
    }).join('')}`
    if ([...select.options].some(option => option.value === previous)) select.value = previous
    if (devices.length > 0 && internalCount === devices.length && !usbListenerTimer) {
      const output = $('usbListenerOutput')
      output.className = 'usb-listener-output disconnected'
      output.innerHTML = '<i data-lucide="circle-alert"></i><div><small>EXTERNAL USB NOT VISIBLE TO XCP</small><b>The scan found only motherboard devices</b><span>If this port’s controller is assigned to a VM, the VM owns the USB and XCP cannot listen to it. Otherwise reconnect the device and scan again.</span></div>'
      createIcons({ icons: { CircleAlert } })
    }
    return devices
  } finally {
    button.disabled = false; button.innerHTML = '<i data-lucide="rotate-cw"></i> Scan attached'; createIcons({ icons: { RotateCw } })
  }
}
async function sampleUsbListener() {
  if (!listenedUsb || usbListenerBusy) return
  usbListenerBusy = true
  const output = $('usbListenerOutput')
  try {
    const devices = await invoke('list_live_usb_devices', { connection: connection() })
    const current = devices.find(device => usbListenIdentity(device) === listenedUsb.identity)
    const selectedOption = [...$('usbListenDevice').options].find(option => option.value === listenedUsb.identity)
    if (!current) {
      if (liveListenedController) {
        liveListenedController = null
        refreshUsbRearModalMap()
      }
      if (selectedOption) selectedOption.textContent = `Disconnected · ${listenedUsb.name}`
      output.className = 'usb-listener-output disconnected'
      output.innerHTML = `<i data-lucide="unplug"></i><div><small>LISTENING · DISCONNECTED</small><b>${escapeHtml(listenedUsb.name)} is not detected</b><span>Move or reconnect it; listening will continue automatically.</span></div>`
      createIcons({ icons: { Unplug } }); return
    }
    const number = hyperBridgeControllerNumber(current.controller)
    if (liveListenedController !== current.controller) {
      liveListenedController = current.controller
      refreshUsbRearModalMap()
    }
    if (selectedOption) {
      const location = number ? `Controller ${number}` : (current.controller || 'Controller unknown')
      selectedOption.textContent = `${location} · ${current.product || current.vendor || listenedUsb.name} · USB ${current.path || 'path unknown'}`
    }
    output.className = 'usb-listener-output connected'
    output.innerHTML = `<i data-lucide="radio-tower"></i><div><small>LIVE USB LOCATION</small><b>${number ? `Controller ${number}` : 'Unnumbered controller'} · ${escapeHtml(current.controller || 'controller unavailable')}</b><span>${escapeHtml(current.product || current.description || listenedUsb.name)} · USB path ${escapeHtml(current.path || 'unknown')} · ${current.speed_mbps >= 1000 ? `${current.speed_mbps / 1000} Gbps` : `${current.speed_mbps} Mbps`}</span></div>`
    createIcons({ icons: { RadioTower } })
  } catch (error) {
    output.className = 'usb-listener-output disconnected'
    output.innerHTML = `<i data-lucide="circle-alert"></i><div><small>LISTENER ERROR</small><b>Could not scan XCP</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  } finally { usbListenerBusy = false }
}
const closeUsbControllerSettings = () => { stopUsbListener(); $('usbControllerSettingsModal').classList.add('hidden') }
$('refreshUsbListenerDevices').addEventListener('click', refreshUsbListenerDevices)
$('closeUsbControllerSettings').addEventListener('click', closeUsbControllerSettings)
$('cancelUsbControllerSettings').addEventListener('click', closeUsbControllerSettings)
$('usbControllerSettingsModal').addEventListener('pointerdown', event => { if (event.target === $('usbControllerSettingsModal')) closeUsbControllerSettings() })
async function openUsbListener() {
  $('usbControllerSettingsModal').classList.remove('hidden')
  refreshUsbRearModalMap()
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP before scanning attached USB devices.')
    await refreshUsbListenerDevices()
  } catch (error) {
    const output = $('usbListenerOutput')
    output.className = 'usb-listener-output disconnected'
    output.innerHTML = `<i data-lucide="circle-alert"></i><div><small>LISTENER ERROR</small><b>Could not scan XCP</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  }
}
$('assignUsbDevice').addEventListener('click', openUsbListener)
$('toggleUsbListener').addEventListener('click', async () => {
  if (usbListenerTimer) { stopUsbListener(); return }
  const select = $('usbListenDevice'), option = select.selectedOptions[0]
  if (!select.value) {
    $('usbListenerOutput').className = 'usb-listener-output disconnected'
    $('usbListenerOutput').innerHTML = '<i data-lucide="circle-alert"></i><div><small>DEVICE REQUIRED</small><b>Choose a USB device first</b><span>Select SSD-PUTA or another attached device from the list.</span></div>'
    createIcons({ icons: { CircleAlert } }); return
  }
  listenedUsb = { identity: select.value, name: option.dataset.name || option.textContent }
  liveListenedController = null
  refreshUsbRearModalMap()
  $('toggleUsbListener').innerHTML = '<i data-lucide="square"></i> Stop listening'
  createIcons({ icons: { Square } })
  await sampleUsbListener()
  usbListenerTimer = setInterval(sampleUsbListener, 1200)
})
let wholeUsbVmSelection = null
let wholeUsbVmLoading = false
const pendingUsbControllerKey = 'hyperbridgePendingUsbControllers'
function readPendingUsbControllers() { try { return JSON.parse(localStorage.getItem(pendingUsbControllerKey) || '[]') } catch { return [] } }
function writePendingUsbControllers(items) { localStorage.setItem(pendingUsbControllerKey, JSON.stringify(items)) }
async function completePendingUsbControllerAssignments() {
  const pending = readPendingUsbControllers()
  if (!pending.length || !(await hydrateSavedConnection())) return
  const remaining = []
  for (const item of pending) {
    try {
      const response = await invoke('configure_usb_controller_passthrough', { connection: connection(), vmUuid: item.vmUuid, vmName: item.vmName, pciId: item.pciId, forceMove: false })
      if (!response.assigned) remaining.push(item)
      else {
        const owners = JSON.parse(localStorage.getItem('hyperbridgeUsbControllerOwners') || '{}')
        owners[item.pciId] = item.vmName; localStorage.setItem('hyperbridgeUsbControllerOwners', JSON.stringify(owners))
        recordServerAction('USB controller assigned', item.vmName, `${item.pciId} was verified in the VM PCI configuration.`, true, 'vm')
      }
    } catch (error) {
      remaining.push(item)
      if (!/needs to be off|current state is running/i.test(String(error))) recordServerAction('USB controller assignment pending', item.vmName, String(error), false, 'vm')
    }
  }
  writePendingUsbControllers(remaining)
}
const updateWholeUsbButton = () => { $('applyWholeUsb').disabled = !wholeUsbVmSelection || (wholeUsbVmSelection.owner !== 'xcp' && !$('confirmWholeUsb').checked) }
const closeWholeUsbModal = () => { $('wholeUsbModal').classList.add('hidden'); wholeUsbVmSelection = null }
const closeWholeUsbSuccess = () => $('wholeUsbSuccessModal').classList.add('hidden')
function selectedRearMapController() {
  const highlighted = document.querySelector('#usbRearMap .rear-usb-options [data-controller].selected')
  const index = Number(highlighted?.dataset.controller)
  const controller = Number.isInteger(index) ? primaryUsbControllerOrder[index] : null
  return controller ? { controller, is_controller: true, name: `Controller ${index + 1}` } : null
}
$('closeWholeUsbModal').addEventListener('click', closeWholeUsbModal)
$('cancelWholeUsb').addEventListener('click', closeWholeUsbModal)
$('wholeUsbModal').addEventListener('pointerdown', event => { if (event.target === $('wholeUsbModal')) closeWholeUsbModal() })
$('closeWholeUsbSuccess').addEventListener('click', closeWholeUsbSuccess)
$('doneWholeUsbSuccess').addEventListener('click', closeWholeUsbSuccess)
$('restartAfterWholeUsb').addEventListener('click', () => {
  closeWholeUsbSuccess()
  openHostPowerModal('reboot', 'Restart', { uuid: 'server', name: monitoredHostName || platformName() })
})
$('wholeUsbSuccessModal').addEventListener('pointerdown', event => { if (event.target === $('wholeUsbSuccessModal')) closeWholeUsbSuccess() })
$('confirmWholeUsb').addEventListener('change', updateWholeUsbButton)
$('usbPassthroughButton').addEventListener('click', () => {
  const controllerSelection = selectedTopologyUsb?.is_controller ? selectedTopologyUsb : selectedRearMapController()
  if (controllerSelection) {
    selectedTopologyUsb = controllerSelection
    openWholeUsbController()
    return
  }
  $('usbPassthroughChoiceModal').classList.remove('hidden')
})
const closeUsbPassthroughChoice = () => $('usbPassthroughChoiceModal').classList.add('hidden')
$('closeUsbPassthroughChoice').addEventListener('click', closeUsbPassthroughChoice)
$('usbPassthroughChoiceModal').addEventListener('pointerdown', event => { if (event.target === $('usbPassthroughChoiceModal')) closeUsbPassthroughChoice() })
function eligibleUsbDestinationVms(vms) {
  let setupVms = []
  try { setupVms = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
  return [...vms]
    .filter(vm => !setupVms.some(setup => setup.uuid === vm.uuid || setup.name === vm.name))
    .sort((left, right) => String(left.name || '').localeCompare(String(right.name || ''), undefined, { sensitivity: 'base', numeric: true }))
}
function renderWholeUsbVmChoices(vms) {
  const sorted = eligibleUsbDestinationVms(vms)
  $('wholeUsbVmList').innerHTML = `<button type="button" class="delete-vm-option usb-vm-option whole-usb-vm-option xcp-owner-option" data-owner="xcp" data-uuid="host" data-name="XCP"><img class="platform-logo" src="/xcp-ng.png" alt="XCP-ng" /><span><b>XCP</b><small>Keep or return this controller to the hypervisor</small></span></button>${sorted.map(vm => `<button type="button" class="delete-vm-option usb-vm-option whole-usb-vm-option" data-owner="vm" data-uuid="${escapeHtml(vm.uuid)}" data-name="${escapeHtml(vm.name)}"><i data-lucide="monitor"></i><span><b>${escapeHtml(vm.name)}</b><small>${escapeHtml(vm.uuid)}</small></span></button>`).join('')}`
  document.querySelectorAll('.whole-usb-vm-option').forEach(option => option.addEventListener('click', () => {
    document.querySelectorAll('.whole-usb-vm-option').forEach(item => item.classList.remove('selected')); option.classList.add('selected')
    wholeUsbVmSelection = { uuid: option.dataset.uuid, name: option.dataset.name, owner: option.dataset.owner }; const isXcp = option.dataset.owner === 'xcp'; $('wholeUsbPowerWarning').classList.toggle('hidden', isXcp); $('wholeUsbRestartConfirm').classList.toggle('hidden', isXcp); updateWholeUsbButton()
  }))
  createIcons({ icons: { Monitor } })
}
async function openWholeUsbController() {
  closeUsbPassthroughChoice()
  if (wholeUsbVmLoading) { $('wholeUsbModal').classList.remove('hidden'); return }
  const result = $('usbTopologyResult')
  selectedTopologyUsb = selectedTopologyUsb?.controller ? selectedTopologyUsb : selectedRearMapController()
  if (!selectedTopologyUsb?.controller) {
    result.className = 'notice error'; result.innerHTML = '<i data-lucide="circle-alert"></i><div><b>Select a USB device first</b><span>Choose one of the USB cards so HyperBridge can identify its physical PCI controller.</span></div>'; createIcons({ icons: { CircleAlert } }); return
  }
  const controller = selectedTopologyUsb.controller
  const physicalPort = selectedTopologyUsb.portLabel ? `<small>PHYSICAL PORT</small><strong>${escapeHtml(selectedTopologyUsb.portLabel)}</strong>` : ''
  wholeUsbVmLoading = true
  $('wholeUsbControllerSummary').innerHTML = `<div>${physicalPort}<small>PCI CONTROLLER</small><strong>${escapeHtml(controller)}</strong></div><p><span class="spinner"></span> Reading connected devices from XCP…</p>`
  wholeUsbVmSelection = null; $('wholeUsbResult').className = 'notice hidden'; $('confirmWholeUsb').checked = false; $('wholeUsbRestartConfirm').classList.remove('hidden'); $('wholeUsbPowerWarning').classList.remove('hidden'); updateWholeUsbButton(); $('wholeUsbModal').classList.remove('hidden')
  const cachedVms = inventory?.vms || []
  let vmChoicesLoaded = cachedVms.length > 0
  if (vmChoicesLoaded) renderWholeUsbVmChoices(cachedVms)
  else $('wholeUsbVmList').innerHTML = '<div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP before configuring controller passthrough.')
    const discoveredVms = await invoke('list_vms', { connection: connection() })
    renderWholeUsbVmChoices(discoveredVms)
    vmChoicesLoaded = true
    const devices = await invoke('list_usb_devices', { connection: connection(), vmUuid: '' })
    topologyUsbDevices = devices
    const affected = devices.filter(device => device.controller === controller)
    const deviceCopy = affected.length
      ? `<p>${affected.length} detected device${affected.length === 1 ? '' : 's'} on this controller:</p><ul>${affected.map(device => `<li><i data-lucide="usb"></i><span><b>${escapeHtml(device.product || device.description || device.vendor || 'USB device')}</b><small>${escapeHtml(device.path)} · ${device.speed_mbps >= 1000 ? `${device.speed_mbps / 1000} Gbps` : `${device.speed_mbps} Mbps`}</small></span></li>`).join('')}</ul>`
      : '<p>Device details are unavailable from XCP. The controller may still have connected devices, especially when it is reserved for PCI passthrough.</p>'
    $('wholeUsbControllerSummary').innerHTML = `<div>${physicalPort}<small>PCI CONTROLLER</small><strong>${escapeHtml(controller)}</strong></div>${deviceCopy}`
    createIcons({ icons: { Usb } })
  } catch (error) { if (!vmChoicesLoaded) $('wholeUsbVmList').innerHTML = `<div class="usb-empty error-text">${escapeHtml(error)}</div>`; $('wholeUsbResult').className = 'notice error'; $('wholeUsbResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>${vmChoicesLoaded ? 'Controller details are unavailable' : 'Could not load VMs'}</b><span>${escapeHtml(error)}</span></div>`; createIcons({ icons: { CircleAlert } }) }
  finally { wholeUsbVmLoading = false }
}
$('wholeUsbController').addEventListener('click', openWholeUsbController)
$('applyWholeUsb').addEventListener('click', async () => {
  const target = wholeUsbVmSelection, controller = selectedTopologyUsb?.controller
  if (!target || !controller || (target.owner !== 'xcp' && !$('confirmWholeUsb').checked)) return
  const result = $('wholeUsbResult'), button = $('applyWholeUsb')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Checking controller'
  try {
    let response
    if (target.owner === 'xcp') response = await invoke('release_usb_controller_to_host', { connection: connection(), pciId: controller })
    else {
      try { response = await invoke('configure_usb_controller_passthrough', { connection: connection(), vmUuid: target.uuid, vmName: target.name, pciId: controller, forceMove: false }) }
      catch (error) {
        const message = String(error)
        if (!message.startsWith('CONTROLLER_ASSIGNED:')) throw error
        const currentOwner = message.slice('CONTROLLER_ASSIGNED:'.length)
        if (!window.confirm(`USB controller ${controller} is currently assigned to ${currentOwner}.\n\nBoth ${currentOwner} and ${target.name} must be completely powered off. Move the controller to ${target.name}?`)) throw new Error(`Controller transfer cancelled. ${currentOwner} remains the owner.`)
        response = await invoke('configure_usb_controller_passthrough', { connection: connection(), vmUuid: target.uuid, vmName: target.name, pciId: controller, forceMove: true })
      }
    }
    const rememberedOwners = JSON.parse(localStorage.getItem('hyperbridgeUsbControllerOwners') || '{}')
    if (response.assigned) rememberedOwners[controller] = target.name
    else delete rememberedOwners[controller]
    localStorage.setItem('hyperbridgeUsbControllerOwners', JSON.stringify(rememberedOwners))
    if (target.owner === 'vm') {
      const pending = readPendingUsbControllers().filter(item => item.pciId !== controller)
      if (!response.assigned) pending.push({ pciId: controller, vmUuid: target.uuid, vmName: target.name })
      writePendingUsbControllers(pending)
    } else writePendingUsbControllers(readPendingUsbControllers().filter(item => item.pciId !== controller))
    const completed = target.owner === 'xcp' || response.assigned
    const title = target.owner === 'xcp' ? 'Controller return prepared' : (response.assigned ? 'Controller configuration verified' : 'XCP restart required')
    const message = `${response.reboot_required ? 'XCP restart required. ' : ''}${response.message}`
    closeWholeUsbModal()
    $('wholeUsbSuccessTitle').textContent = title
    const successNotice = $('wholeUsbSuccessHeading').closest('.notice')
    successNotice.classList.toggle('success', completed)
    successNotice.classList.toggle('error', !completed)
    successNotice.querySelector('svg, [data-lucide]')?.setAttribute('data-lucide', completed ? 'check-circle-2' : 'circle-alert')
    $('wholeUsbSuccessHeading').textContent = target.owner === 'xcp' ? 'The controller is designated for XCP' : (response.assigned ? 'XCP confirmed the PCI configuration — USB detection is separate' : 'Controller prepared — assignment is not complete')
    $('wholeUsbSuccessMessage').textContent = message
    $('restartAfterWholeUsb').classList.toggle('hidden', !response.reboot_required)
    $('wholeUsbSuccessModal').classList.remove('hidden')
    createIcons({ icons: { CheckCircle2, CircleAlert, RotateCw } })
    await loadUsbTopology('', true)
  } catch (error) { result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Controller passthrough was not changed</b><span>${escapeHtml(error)}</span></div>`; createIcons({ icons: { CircleAlert } }) }
  finally { button.innerHTML = 'Configure whole controller'; updateWholeUsbButton() }
})

function setGpuPassthroughState(enabled) {
  gpuPassthroughEnabled = enabled
  localStorage.setItem('xcpCoreGpuPassthrough', enabled ? 'enabled' : 'disabled')
  $('configureGpuPassthrough').innerHTML = `<i data-lucide="settings"></i> ${enabled ? 'Undo GPU Passthrough' : 'GPU Passthrough Setup'}`
  createIcons({ icons: { Settings } })
}
async function refreshGpuPassthroughState() {
  setGpuPassthroughState(gpuPassthroughEnabled)
  try { setGpuPassthroughState(await invoke('gpu_passthrough_status', { connection: connection(), vmName: localStorage.getItem('xcpCoreGpuVmName') || 'Windows 11 AI' })) } catch {}
}
async function refreshGpuAssignment() {
  const card = $('gpuAssignment')
  card.innerHTML = '<span class="spinner"></span><div><small>Current assignment</small><b>Checking XCP-ng…</b></div>'
  try {
    if (selectedPlatform !== 'xcp') throw new Error(`GPU assignment is not connected for ${platformName()} yet.`)
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP to read the GPU assignment.')
    const vms = await invoke('list_vms', { connection: connection() })
    let assigned = ''
    for (const vm of vms) {
      if (await invoke('gpu_passthrough_status', { connection: connection(), vmName: vm.name })) { assigned = vm.name; break }
    }
    card.classList.toggle('assigned', Boolean(assigned))
    card.innerHTML = `<i data-lucide="${assigned ? 'check-circle-2' : 'circle-alert'}"></i><div><small>Current assignment</small><b>${escapeHtml(assigned || 'No VM assigned')}</b><span>${assigned ? 'The NVIDIA GPU is passed through to this virtual machine.' : 'The GPU is currently available to the hypervisor or not configured.'}</span></div>`
    createIcons({ icons: { CheckCircle2, CircleAlert } })
  } catch (error) {
    card.classList.remove('assigned'); card.innerHTML = `<i data-lucide="circle-alert"></i><div><small>Current assignment</small><b>Unavailable</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  }
}
$('navGpu').addEventListener('click', () => { showTool('gpu'); refreshGpuPassthroughState(); refreshGpuAssignment() })
$('configureGpuPassthrough').addEventListener('click', () => {
  $('gpuWarningTitle').textContent = gpuPassthroughEnabled ? 'Restore the GPU to XCP-ng?' : 'GPU passthrough can remove local video'
  $('gpuWarningCopy').textContent = gpuPassthroughEnabled ? 'This returns the NVIDIA card to the XCP-ng host. If the assigned VM still exists, it must be shut down first. If that VM was deleted, HyperBridge will restore the GPU directly at the host level.' : 'XCP-ng will hand the NVIDIA card to Windows 11 AI. If the server monitor is connected to that card by HDMI or DisplayPort, the XCP-ng screen will go black after the host restarts.'
  $('gpuWarningNoticeTitle').textContent = gpuPassthroughEnabled ? 'A host reboot is required' : 'Before continuing'
  $('gpuWarningNoticeCopy').textContent = gpuPassthroughEnabled ? 'A deleted VM will not block recovery. HyperBridge restores dom0 access to every detected NVIDIA PCI function.' : 'Use another display adapter for the XCP-ng console, or be ready to manage the server remotely.'
  $('confirmGpuPassthrough').textContent = gpuPassthroughEnabled ? 'Undo GPU Passthrough' : 'I understand — continue'
  $('gpuWarningModal').classList.remove('hidden')
})
const closeGpuWarning = () => $('gpuWarningModal').classList.add('hidden')
$('closeGpuWarning').addEventListener('click', closeGpuWarning)
$('cancelGpuWarning').addEventListener('click', closeGpuWarning)
$('gpuWarningModal').addEventListener('pointerdown', event => { if (event.target === $('gpuWarningModal')) closeGpuWarning() })
let gpuVmSelection = null
let lastGpuPassthroughError = ''
async function applyGpuPassthroughChange(undoing, vmName) {
  let succeeded = false
  lastGpuPassthroughError = ''
  const button = $('configureGpuPassthrough')
  const xcpStep = document.querySelector('.gpu-steps li:nth-child(2)')
  document.querySelectorAll('.gpu-steps li').forEach(step => step.classList.remove('current'))
  xcpStep.classList.add('current')
  const result = $('gpuPassthroughResult')
  button.disabled = true; result.className = 'notice hidden'
  try {
    const response = await invoke(undoing ? 'undo_gpu_passthrough' : 'configure_gpu_passthrough', { connection: connection(), vmName })
    const assigned = undoing ? false : response.assigned
    const message = undoing ? response : response.message
    setGpuPassthroughState(assigned)
    if (undoing) localStorage.removeItem('xcpCoreGpuVmName'); else localStorage.setItem('xcpCoreGpuVmName', vmName)
    result.className = 'notice success'; result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>${undoing ? 'GPU passthrough was undone' : assigned ? 'NVIDIA passthrough is configured' : 'Host prepared · restart required'}</b><span>${escapeHtml(message)}</span></div>`
    succeeded = true
    xcpStep.classList.remove('current'); xcpStep.classList.toggle('done', assigned); document.querySelector('.gpu-steps li:nth-child(3)').classList.toggle('done', assigned)
  } catch (error) {
    lastGpuPassthroughError = String(error)
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>GPU passthrough was not changed</b><span>${escapeHtml(error)}</span></div>`
  } finally {
    button.disabled = false; createIcons({ icons: { Settings, CheckCircle2, CircleAlert } })
  }
  return succeeded
}
$('confirmGpuPassthrough').addEventListener('click', async () => {
  const undoing = gpuPassthroughEnabled
  closeGpuWarning()
  if (undoing) {
    await applyGpuPassthroughChange(true, localStorage.getItem('xcpCoreGpuVmName') || 'Windows 11 AI')
    return
  }
  if (selectedPlatform !== 'xcp') {
    const result = $('gpuPassthroughResult'); result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Select XCP first</b><span>GPU passthrough is currently implemented for the XCP server.</span></div>`; createIcons({ icons: { CircleAlert } }); return
  }
  gpuVmSelection = null; $('gpuVmPowerWarningName').textContent = 'The selected machine'; $('applyGpuVm').disabled = true; $('gpuVmResult').className = 'notice hidden'; $('gpuVmModal').classList.remove('hidden')
  $('gpuVmList').innerHTML = '<div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP-ng before selecting a VM.')
    const vms = await invoke('list_vms', { connection: connection() })
    $('gpuVmList').innerHTML = vms.length ? vms.map(vm => `<button type="button" class="delete-vm-option gpu-vm-option" data-uuid="${escapeHtml(vm.uuid)}" data-name="${escapeHtml(vm.name)}"><i data-lucide="monitor"></i><span><b>${escapeHtml(vm.name)}</b><small>${escapeHtml(vm.uuid)}</small></span></button>`).join('') : '<div class="usb-empty">No VMs were found on this XCP server.</div>'
    document.querySelectorAll('.gpu-vm-option').forEach(option => option.addEventListener('click', () => {
      document.querySelectorAll('.gpu-vm-option').forEach(item => item.classList.remove('selected')); option.classList.add('selected')
      gpuVmSelection = { uuid: option.dataset.uuid, name: option.dataset.name }; $('gpuVmPowerWarningName').textContent = option.dataset.name; $('applyGpuVm').disabled = false
    }))
    createIcons({ icons: { Monitor } })
  } catch (error) { $('gpuVmList').innerHTML = `<div class="usb-empty error-text">${escapeHtml(error)}</div>` }
})
const closeGpuVmModal = () => { $('gpuVmModal').classList.add('hidden'); gpuVmSelection = null }
$('closeGpuVmModal').addEventListener('click', closeGpuVmModal)
$('cancelGpuVm').addEventListener('click', closeGpuVmModal)
$('gpuVmModal').addEventListener('pointerdown', event => { if (event.target === $('gpuVmModal')) closeGpuVmModal() })
$('applyGpuVm').addEventListener('click', async () => {
  if (!gpuVmSelection) return
  const selected = { ...gpuVmSelection }, button = $('applyGpuVm')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Applying passthrough'
  try {
    const succeeded = await applyGpuPassthroughChange(false, selected.name)
    if (succeeded) closeGpuVmModal()
    else { $('gpuVmResult').className = 'notice error'; $('gpuVmResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>GPU passthrough was not applied</b><span>${escapeHtml(lastGpuPassthroughError || 'XCP-ng did not return an error description.')}</span></div>`; createIcons({ icons: { CircleAlert } }) }
  } finally { button.innerHTML = 'Apply GPU passthrough'; button.disabled = !gpuVmSelection }
})
const closeSwitchGpuModal = () => $('switchGpuModal').classList.add('hidden')
$('closeSwitchGpuModal').addEventListener('click', closeSwitchGpuModal)
$('cancelSwitchGpu').addEventListener('click', closeSwitchGpuModal)
$('switchGpuModal').addEventListener('pointerdown', event => { if (event.target === $('switchGpuModal')) closeSwitchGpuModal() })
$('switchGpuVm').addEventListener('change', () => {
  const option = $('switchGpuVm').selectedOptions[0]
  $('applySwitchGpu').disabled = !option?.value
})
$('switchGpuPassthrough').addEventListener('click', async () => {
  $('switchGpuModal').classList.remove('hidden')
  $('switchGpuResult').className = 'notice hidden'
  $('applySwitchGpu').disabled = true
  const current = localStorage.getItem('xcpCoreGpuVmName') || ''
  $('switchGpuCurrent').textContent = current ? `Current assignment: ${current}` : 'Current assignment: HyperBridge will detect it on XCP.'
  $('switchGpuVm').innerHTML = '<option value="">Loading VMs…</option>'
  try {
    if (selectedPlatform !== 'xcp') throw new Error('Switch GPU Passthrough is currently available for the XCP hypervisor.')
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP before switching GPU passthrough.')
    const vms = await invoke('list_vms', { connection: connection() })
    $('switchGpuVm').innerHTML = `<option value="">Select the destination VM</option>${vms.map(vm => `<option value="${escapeHtml(vm.uuid)}" data-name="${escapeHtml(vm.name)}">${escapeHtml(vm.name)}</option>`).join('')}`
  } catch (error) {
    $('switchGpuVm').innerHTML = '<option value="">VM list unavailable</option>'
    $('switchGpuResult').className = 'notice error'
    $('switchGpuResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>Could not load the VM list</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  }
})
$('applySwitchGpu').addEventListener('click', async () => {
  const option = $('switchGpuVm').selectedOptions[0]
  if (!option?.value) return
  const target = { uuid: option.value, name: option.dataset.name }
  const result = $('switchGpuResult'), button = $('applySwitchGpu')
  const logId = recordServerAction('Switch GPU', target.name, 'Validating VM power states and PCI assignments…', true, 'vm')
  button.disabled = true; result.className = 'notice hidden'
  try {
    const message = await invoke('switch_gpu_passthrough', { connection: connection(), targetVmUuid: target.uuid, targetVmName: target.name })
    localStorage.setItem('xcpCoreGpuVmName', target.name)
    setGpuPassthroughState(true)
    $('switchGpuCurrent').textContent = `Current assignment: ${target.name}`
    result.className = 'notice success'
    result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>GPU passthrough switched</b><span>${escapeHtml(message)}</span></div>`
    updateServerAction(logId, message, true)
  } catch (error) {
    result.className = 'notice error'
    result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>GPU passthrough was not switched</b><span>${escapeHtml(error)}</span></div>`
    updateServerAction(logId, String(error), false)
  } finally {
    button.disabled = !$('switchGpuVm').value
    createIcons({ icons: { CheckCircle2, CircleAlert } })
  }
})
$('navUsers').addEventListener('click', () => { refreshUserVmOptions(); showTool('users') })
$('navVms').addEventListener('click', () => openVmDashboard({ uuid: 'server', name: platformName(), kind: 'server' }))
function openPxeWorkbench() {
  showTool('pxe-workbench')
  document.querySelector('.hero h1').textContent = 'WorkBench On Omniplex D15U003'
  document.querySelector('.hero > div > p:last-child').textContent = ''
}
$('navPxeWorkbench').addEventListener('click', openPxeWorkbench)
$('pxeWorkbenchTab').addEventListener('click', openPxeWorkbench)
document.querySelectorAll('[data-open-stage]').forEach(card => card.addEventListener('click', () => {
  $('setupStartHere').classList.add('hidden')
  openSetupStage(Number(card.dataset.openStage), true)
}))
$('closeSetupModal').addEventListener('click', () => $('setupModal').classList.add('hidden'))
$('setupModal').addEventListener('pointerdown', event => { if (event.target === $('setupModal')) $('setupModal').classList.add('hidden') })

const formatBytes = bytes => {
  let amount = Number(bytes) || 0
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let unit = 0
  while (amount >= 1024 && unit < units.length - 1) { amount /= 1024; unit += 1 }
  return `${unit >= 3 ? amount.toFixed(amount >= 100 ? 0 : 1) : Math.round(amount)} ${units[unit]}`
}

function renderVmResourceMini(stats = null) {
  const resources = stats ? [
    { key: 'ram', title: 'RAM', icon: 'memory-stick', value: formatBytes(stats.ram_total).replace('.0 ', ' ') },
    { key: 'cpu', title: 'CPU', icon: 'cpu', value: `${stats.cpu_count} vCPU${stats.cpu_count === 1 ? '' : 's'}` },
    { key: 'storage', title: 'Storage', icon: 'hard-drive', value: formatBytes(stats.storage_total).replace('.0 ', ' ') }
  ] : [
    { key: 'ram', title: 'RAM', icon: 'memory-stick', value: '—' },
    { key: 'cpu', title: 'CPU', icon: 'cpu', value: '—' },
    { key: 'storage', title: 'Storage', icon: 'hard-drive', value: '—' }
  ]
  $('dashboardResourceMini').innerHTML = resources.map(pane => `<article class="resource-mini ${pane.key}-mini"><i data-lucide="${pane.icon}"></i><span>${pane.title}</span><strong>${pane.value}</strong></article>`).join('')
  $('dashboardResourceMini').classList.remove('hidden')
  createIcons({ icons: { Cpu, MemoryStick, HardDrive } })
}

function guestTelemetryTarget(vm) {
  if (!vm || vm.uuid === 'all' || vm.uuid === 'server') return { vmAddress: '', guestUsername: '' }
  const liveVm = inventory?.vms?.find(item => item.uuid === vm.uuid || item.name === vm.name)
  let saved = {}
  try { saved = JSON.parse(localStorage.getItem(`hyperbridge-omnirig-${vm.uuid}`) || '{}') } catch {}
  const windows = /windows/i.test(vm.os || vm.name || '')
  return {
    vmAddress: liveVm?.address || vm.address || saved.host || (windows ? '192.0.2.31' : '192.0.2.88'),
    guestUsername: saved.username || (windows ? 'AI2' : 'jon')
  }
}

async function loadVmResourceMini(vm) {
  if (!vm?.uuid || vm.uuid === 'all' || vm.uuid === 'server') return
  renderVmResourceMini()
  try {
    const stats = await invoke('dashboard_stats', { connection: connection(), vmUuid: vm.uuid, vmName: vm.name, ...guestTelemetryTarget(vm), allVms: false })
    const activeUuid = !$('finishSetupView').classList.contains('hidden') ? $('finishSetupView').dataset.uuid : $('consoleView').dataset.uuid
    if (activeUuid === vm.uuid) renderVmResourceMini(stats)
  } catch {}
}

const dashboardHistory = new Map()
const dashboardLatest = new Map()
function dashboardKey(vmUuid = $('consoleView').dataset.uuid) { return `${selectedPlatform}:${value('host')}:${vmUuid}` }
function renderDashboard(allVms, stats = null, error = '') {
  const key = dashboardKey(), history = dashboardHistory.get(key) || []
  stats = stats || dashboardLatest.get(key) || null
  $('dashboardGrid').classList.toggle('individual', !allVms)
  const individualVm = !allVms && $('consoleView').dataset.uuid !== 'server'
  $('dashboardResourceMini').classList.toggle('hidden', !individualVm)
  if (individualVm) renderVmResourceMini(stats); else $('dashboardResourceMini').innerHTML = ''
  $('dashboardGrid').innerHTML = dashboardMarkup(allVms, stats, history, error)
  createIcons({ icons: { Cloud, Server, Monitor, SlidersHorizontal, Cpu, MemoryStick, HardDrive, TriangleAlert, ListTodo, Users, CheckCircle2, CircleAlert } })
}

let dashboardRefresh = null
let activeDashboardVm = null
const dashboardRequests = new Set()
async function loadDashboard(vm) {
  const selected = vm.uuid, key = dashboardKey(vm.uuid)
  if (vm.uuid === 'server' || dashboardRequests.has(key) || document.hidden) return
  dashboardRequests.add(key)
  try {
    if (selectedPlatform !== 'xcp') throw new Error('Telemetry is not connected for this hypervisor yet.')
    if (!(await hydrateSavedConnection())) throw new Error('Connect to the hypervisor to receive live telemetry.')
    const stats = await invoke('dashboard_stats', { connection: connection(), vmUuid: vm.uuid, vmName: vm.name, ...guestTelemetryTarget(vm), allVms: vm.uuid === 'all' })
    const now = Date.now(), history = (dashboardHistory.get(key) || []).filter(p => now-p.time <= 300000)
    history.push(sampleStats(stats, now)); dashboardHistory.set(key, history); dashboardLatest.set(key, stats)
    if (dashboardKey() === key) renderDashboard(vm.uuid === 'all', stats)
  } catch (error) {
    if (dashboardKey() === key) renderDashboard(vm.uuid === 'all', null, `Live data unavailable: ${String(error)}`)
  } finally { dashboardRequests.delete(key) }
}

function openVmDashboard(vm) {
  if (selectedPlatform === 'fire-tv') {
    clearInterval(dashboardRefresh)
    activeDashboardVm = null
    contextVm = null
    const layout = vm.uuid === 'fire-tv-layout'
    showTool(layout ? 'fire-tv' : 'fire-tv-home')
    $('navVms').classList.add('active')
    document.querySelector('.hero h1').textContent = layout ? 'Projectivy' : 'Fire TV'
    document.querySelector('.hero > div > p:last-child').textContent = ''
    return
  }
  if (selectedPlatform === 'pxe') {
    clearInterval(dashboardRefresh)
    activeDashboardVm = null
    contextVm = null
    showTool('pxe-server')
    $('navVms').classList.add('active')
    document.querySelector('.hero h1').textContent = 'UEFI iPXE Server'
    document.querySelector('.hero > div > p:last-child').textContent = ''
    return
  }
  if (isRemoteComputerPlatform()) {
    clearInterval(dashboardRefresh)
    activeDashboardVm = null
    contextVm = null
    showTool('individual')
    $('navVms').classList.add('active')
    const performance = vm.uuid === 'performance'
    document.querySelector('.hero h1').textContent = performance ? 'Performance' : 'Remote PC'
    document.querySelector('.hero > div > p:last-child').textContent = ''
    $('remoteComputerStatus').textContent = performance ? 'CPU, memory, and storage readings require a connected remote computer.' : 'No remote computer is configured.'
    $('removeRemoteComputer').classList.toggle('hidden', performance)
    document.querySelectorAll('[data-computer-tab]').forEach(tab => {
      const active = tab.dataset.computerTab === (performance ? 'performance' : 'server')
      tab.classList.toggle('active', active)
      tab.setAttribute('aria-pressed', String(active))
    })
    return
  }
  activeDashboardVm = vm
  contextVm = vm
  markVmSelected(vm)
  $('consoleVmName').textContent = vm.name
  $('consoleView').dataset.uuid = vm.uuid
  $('consoleView').classList.toggle('server-dashboard', vm.uuid === 'server')
  renderDashboard(vm.uuid === 'all')
  showTool('dashboard')
  clearInterval(dashboardRefresh)
  loadDashboard(vm)
  dashboardRefresh = setInterval(() => {
    if (!$('consoleView').classList.contains('hidden')) loadDashboard(vm)
  }, 5000)
}

document.addEventListener('visibilitychange', () => {
  if (!document.hidden && activeDashboardVm && !$('consoleView').classList.contains('hidden')) loadDashboard(activeDashboardVm)
})

let activeRfb = null
let autoBootWindowsInstaller = false
let windowsInstallRunning = false
let installConsoleReconnectTimer = null
let consoleDisplayWatchdog = null
let blackConsoleSamples = 0
function installOsFor(vm = {}) {
  const hint = `${vm.os || ''} ${vm.name || ''} ${vm.iso || ''}`.toLowerCase()
  if (hint.includes('ubuntu')) return { key: 'ubuntu', label: 'Ubuntu', unattended: false }
  if (hint.includes('debian')) return { key: 'debian', label: 'Debian', unattended: false }
  if (hint.includes('linux')) return { key: 'linux', label: 'Linux', unattended: false }
  if (hint.includes('windows') || hint.includes('win11') || hint.includes('win10')) return { key: 'windows', label: 'Windows', unattended: true }
  return { key: 'os', label: 'OS', unattended: false }
}
function stopConsoleDisplayWatchdog() { clearInterval(consoleDisplayWatchdog); consoleDisplayWatchdog = null; blackConsoleSamples = 0 }
function startConsoleDisplayWatchdog() {
  stopConsoleDisplayWatchdog()
  consoleDisplayWatchdog = setInterval(() => {
    if ($('finishSetupView').classList.contains('hidden')) { stopConsoleDisplayWatchdog(); return }
    const canvas = $('rfbScreen').querySelector('canvas')
    if (!canvas || !canvas.width || !canvas.height) { blackConsoleSamples += 1 }
    else {
      try {
        const context = canvas.getContext('2d', { willReadFrequently: true })
        const points = [[.2,.2],[.5,.2],[.8,.2],[.2,.5],[.5,.5],[.8,.5],[.2,.8],[.5,.8],[.8,.8]]
        const black = points.every(([x,y]) => { const pixel=context.getImageData(Math.floor(canvas.width*x),Math.floor(canvas.height*y),1,1).data; return pixel[0]<12&&pixel[1]<12&&pixel[2]<12 })
        blackConsoleSamples = black ? blackConsoleSamples + 1 : 0
      } catch { blackConsoleSamples = 0 }
    }
    if (blackConsoleSamples >= 3 && !$('connectDisplay').disabled) {
      blackConsoleSamples = 0
      $('finishVmState').textContent = 'Black display detected · reconnecting automatically…'
      connectVmConsole()
    }
  }, 4000)
}
function showHaltedVmState() {
  stopConsoleDisplayWatchdog(); clearTimeout(installConsoleReconnectTimer)
  if (activeRfb) { activeRfb.__xcpIntentionalClose = true; activeRfb.disconnect(); activeRfb = null }
  $('rfbScreen').classList.add('hidden'); $('nativeConsoleScreen').classList.remove('hidden'); $('nativeConsoleScreen').classList.add('vm-halted')
  $('finishVmState').textContent = 'VM halted'; $('installStage').textContent = 'This virtual machine is powered off'; $('installDetail').textContent = 'Power it on here and HyperBridge will reconnect the display automatically.'; $('powerOnVm').classList.remove('hidden')
}
async function connectVmConsole() {
  clearTimeout(installConsoleReconnectTimer)
  if ($('finishSetupView').classList.contains('hidden')) return
  const uuid = $('finishSetupView').dataset.uuid, vmName = $('finishVmName').textContent
  if (!(await hydrateSavedConnection())) {
    $('finishVmState').textContent = 'XCP-ng credentials required'
    $('installDetail').textContent = 'Enter the XCP-ng root password in the connection box, then Remote Desktop will reconnect.'
    $('quickHost').value = value('host'); $('quickPort').value = value('port'); $('quickUsername').value = value('username'); $('quickPassword').value = ''
    $('quickConnect').classList.remove('hidden'); setTimeout(() => $('quickPassword').focus(), 0)
    return
  }
  $('connectDisplay').disabled = true; $('connectDisplay').textContent = 'Connecting…'; $('finishVmState').textContent = 'Opening secure display tunnel…'
  try {
    if (activeRfb) { activeRfb.__xcpIntentionalClose = true; activeRfb.disconnect(); activeRfb = null }
    const response = await invoke('start_console_proxy', { connection: connection(), vmUuid: uuid, vmName })
    $('rfbScreen').innerHTML = ''; $('rfbScreen').classList.remove('hidden')
    activeRfb = new RFB($('rfbScreen'), `ws://127.0.0.1:${response.port}`)
    activeRfb.scaleViewport = true; activeRfb.resizeSession = false; activeRfb.viewOnly = false; activeRfb.focusOnClick = true
    $('rfbScreen').onpointerdown = () => requestAnimationFrame(() => activeRfb?.focus())
    activeRfb.addEventListener('connect', () => {
      $('powerOnVm').classList.add('hidden'); $('nativeConsoleScreen').classList.remove('vm-halted')
      $('nativeConsoleScreen').classList.add('hidden'); $('finishVmState').textContent = 'Live display connected'; $('connectDisplay').textContent = 'Reconnect display'; $('sendCtrlAltDel').disabled = false; if (!$('finishSetupView').classList.contains('remote-mode')) $('markDesktopReady').classList.remove('hidden'); activeRfb.focus()
      startConsoleDisplayWatchdog()
      if (autoBootWindowsInstaller) {
        autoBootWindowsInstaller = false
        ;[0, 350, 700, 1050].forEach(delay => setTimeout(() => { try { activeRfb?.sendKey(0x20, 'Space') } catch {} }, delay))
        $('finishVmState').textContent = 'Windows installer boot key sent automatically'
      }
    })
    activeRfb.addEventListener('disconnect', event => {
      $('sendCtrlAltDel').disabled = true
      if (!event.currentTarget.__xcpIntentionalClose && !$('finishSetupView').classList.contains('hidden')) {
        stopConsoleDisplayWatchdog()
        $('rfbScreen').classList.add('hidden'); $('nativeConsoleScreen').classList.remove('hidden')
        if (windowsInstallRunning) {
          $('finishVmState').textContent = 'Windows restarted · reconnecting display…'
          $('installDetail').textContent = 'Windows Setup rebooted the VM. HyperBridge will reconnect automatically; the installation is still running.'
          clearTimeout(installConsoleReconnectTimer)
          installConsoleReconnectTimer = setTimeout(connectVmConsole, 3000)
        } else {
          $('finishVmState').textContent = 'Display interrupted · reconnecting…'
          $('installDetail').textContent = 'HyperBridge is restoring the VM display automatically.'
          clearTimeout(installConsoleReconnectTimer)
          installConsoleReconnectTimer = setTimeout(connectVmConsole, 3000)
        }
      }
    })
    activeRfb.addEventListener('securityfailure', event => { $('finishVmState').textContent = `Display security error: ${event.detail.reason || 'unknown error'}` })
  } catch (error) {
    const message = String(error)
    if (message.toLowerCase().includes('halted')) { showHaltedVmState(); return }
    $('rfbScreen').classList.add('hidden'); $('nativeConsoleScreen').classList.remove('hidden'); $('finishVmState').textContent = message; $('installDetail').textContent = message
    if (!$('finishSetupView').classList.contains('hidden')) {
      $('finishVmState').textContent = windowsInstallRunning ? 'Waiting for Windows display…' : 'Waiting for VM display…'
      $('installDetail').textContent = windowsInstallRunning ? 'The VM is between installation reboots. HyperBridge will try the display again automatically.' : 'The display is not ready yet. HyperBridge will retry automatically.'
      clearTimeout(installConsoleReconnectTimer)
      installConsoleReconnectTimer = setTimeout(connectVmConsole, 4000)
    }
  } finally { $('connectDisplay').disabled = false; if ($('connectDisplay').textContent === 'Connecting…') $('connectDisplay').textContent = 'Open display' }
}

function openFinishSetup(vm, beginWindowsInstall = false) {
  const os = installOsFor(vm)
  $('startFinishVm').classList.toggle('hidden', os.key === 'windows'); $('connectDisplay').classList.remove('hidden'); $('sendCtrlAltDel').classList.remove('hidden')
  $('finishSetupView').classList.remove('remote-mode'); document.querySelector('.finish-head .eyebrow').textContent = `${os.label} installation`
  $('finishSetupView').dataset.uuid = vm.uuid
  $('finishSetupView').dataset.name = vm.name
  $('finishSetupView').dataset.os = os.key
  $('finishVmName').textContent = vm.name
  $('setupVmTaskName').textContent = `Install ${os.label}`
  $('setupChecklistTitle').textContent = 'VM setup'
  $('setupStartHere').classList.add('hidden')
  $('setupConnectTask').classList.remove('needs-start')
  ;[$('setupConnectTask'), $('setupConfigureTask'), $('setupReviewTask')].forEach(task => task.classList.add('done'))
  $('setupVmTask').classList.remove('done'); $('setupVmTask').classList.add('active'); $('setupVmTaskDetail').textContent = `Continue installation on ${vm.name}`
  $('setupVmTask').classList.add('needs-install')
  const rememberedInstall = localStorage.getItem(`xcpCoreInstall:${vm.uuid}`) === 'running'
  $('markDesktopReady').classList.toggle('hidden', !rememberedInstall)
  $('consoleMachineName').textContent = vm.name
  windowsInstallRunning = rememberedInstall
  $('finishVmState').textContent = rememberedInstall ? `${os.label} installation in progress` : 'Ready to connect'
  $('nativeConsoleScreen').className = 'native-console-screen'
  $('installStateBadge').querySelector('span').textContent = rememberedInstall ? 'Installing' : 'Ready'
  $('installStage').textContent = rememberedInstall ? `${os.label} Setup is running` : `Ready to install ${os.label}`
  $('installDetail').textContent = rememberedInstall ? 'The VM may reboot several times. HyperBridge will reconnect the display automatically.' : os.unattended ? 'Enter the Windows account information to begin unattended installation.' : `Start the ${os.label} installer, choose Install ${os.label} (not the live or Try option), and install it onto the virtual disk.`
  $('startFinishVm').textContent = os.unattended ? 'Install Windows' : `Start ${os.label} Installer`
  $('installElapsed').textContent = rememberedInstall ? 'Installation remains in progress' : 'Not started'
  showTool('finish')
  syncActiveVmSetupHeader()
  loadVmResourceMini(vm)
  setTimeout(connectVmConsole, 150)
  if (beginWindowsInstall && os.key === 'windows' && !rememberedInstall) {
    $('finishVmState').textContent = 'Windows installation setup'
    $('installStateBadge').querySelector('span').textContent = 'Installing'
    $('installStage').textContent = 'Preparing Windows installation'
    $('installDetail').textContent = 'Enter the Windows account details to begin unattended installation.'
    setTimeout(openWindowsInstallAccount, 250)
  }
}

function openRemoteDesktop(vm) {
  $('startFinishVm').classList.remove('hidden'); $('connectDisplay').classList.remove('hidden'); $('sendCtrlAltDel').classList.remove('hidden')
  $('finishSetupView').classList.add('remote-mode'); $('finishSetupView').dataset.uuid = vm.uuid
  $('finishVmName').textContent = vm.name; $('consoleMachineName').textContent = vm.name; document.querySelector('.finish-head .eyebrow').textContent = 'Remote Desktop'
  $('installStage').textContent = 'Connecting to the VM display'; $('installDetail').textContent = 'HyperBridge is opening the secure remote display tunnel.'; $('installElapsed').textContent = 'Keyboard and mouse will activate when connected.'
  showTool('remote')
  setTimeout(connectVmConsole, 0)
}

let contextVm = null
function markVmSelected(vm) {
  document.querySelectorAll('.vm-tab').forEach(tab => tab.classList.toggle('active', tab.dataset.uuid === vm.uuid || (!!vm.name && tab.dataset.name === vm.name)))
  document.querySelectorAll('.created-vm-card').forEach(card => card.classList.toggle('active', card.dataset.uuid === vm.uuid || (!!vm.name && card.dataset.name === vm.name)))
}
function showVmContextMenu(event, vm) {
  event.preventDefault(); event.stopPropagation(); contextVm = vm; markVmSelected(vm)
  const menu = $('vmContextMenu'); menu.classList.remove('hidden')
  const width = 235, height = 282
  menu.style.left = `${Math.min(event.clientX, window.innerWidth - width - 8)}px`
  menu.style.top = `${Math.min(event.clientY, window.innerHeight - height - 8)}px`
}
$('openMonitorControls').addEventListener('click', () => { if (contextVm) openVmDashboard(contextVm); $('vmContextMenu').classList.add('hidden') })
$('keepVmOff').addEventListener('click', async () => {
  const vm = contextVm; $('vmContextMenu').classList.add('hidden'); if (!vm) return
  if (!(await hydrateSavedConnection())) { window.alert('Connect to XCP-ng before controlling this VM.'); return }
  if (!window.confirm(`Shut down ${vm.name} and keep it powered off?`)) return
  const activityId = recordServerAction('VM shutdown', vm.name, 'Graceful shutdown in progress…', true, 'vm')
  $('dashboardPowerStatus').textContent = `Shutting down ${vm.name}…`
  try {
    let message
    try { message = await invoke('vm_keep_off', { connection: connection(), vmUuid: vm.uuid, force: false }) }
    catch (error) {
      if (!String(error).includes('VM_STILL_RUNNING:')) throw error
      updateServerAction(activityId, 'Graceful shutdown was ignored. Waiting for force-off confirmation.', true)
      if (!window.confirm(`${vm.name} did not respond within 12 seconds. Force it off now?\n\nUnsaved work inside the VM may be lost.`)) throw new Error('Shutdown cancelled. The VM remains running, but automatic power-on is disabled.')
      message = await invoke('vm_keep_off', { connection: connection(), vmUuid: vm.uuid, force: true })
    }
    updateServerAction(activityId, message, true); $('dashboardPowerStatus').textContent = `${vm.name} is powered off and will remain off.`
    if (!$('finishSetupView').classList.contains('hidden')) showHaltedVmState()
  } catch (error) { const message = String(error); updateServerAction(activityId, message, false); $('dashboardPowerStatus').textContent = powerControlMessage(message); window.alert(message) }
})
$('restartVm').addEventListener('click', async () => {
  const vm = contextVm; $('vmContextMenu').classList.add('hidden'); if (!vm) return
  if (!(await hydrateSavedConnection())) { window.alert('Connect to XCP-ng before controlling this VM.'); return }
  if (!window.confirm(`Restart ${vm.name}?`)) return
  try {
    const state = await invoke('vm_power', { connection: connection(), vmUuid: vm.uuid, action: 'reboot' })
    recordServerAction('Restart VM', vm.name, `VM restart requested · ${state}`, true, 'vm')
  } catch (error) { recordServerAction('VM restart failed', vm.name, String(error), false, 'vm'); window.alert(String(error)) }
})
let usbVmSelection = null
async function openUsbVmSelection() {
  usbVmSelection = null; $('continueUsbVm').disabled = true; $('usbVmResult').className = 'notice hidden'; $('usbVmModal').classList.remove('hidden')
  $('usbVmList').innerHTML = '<div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP-ng before selecting a VM.')
    const vms = eligibleUsbDestinationVms(await invoke('list_vms', { connection: connection() }))
    $('usbVmList').innerHTML = vms.length ? vms.map(vm => `<button type="button" class="delete-vm-option usb-vm-option" data-uuid="${escapeHtml(vm.uuid)}" data-name="${escapeHtml(vm.name)}"><i data-lucide="monitor"></i><span><b>${escapeHtml(vm.name)}</b><small>${escapeHtml(vm.uuid)}</small></span></button>`).join('') : '<div class="usb-empty">No VMs were found on this XCP server.</div>'
    document.querySelectorAll('.usb-vm-option').forEach(option => option.addEventListener('click', () => {
      document.querySelectorAll('.usb-vm-option').forEach(item => item.classList.remove('selected')); option.classList.add('selected')
      usbVmSelection = { uuid: option.dataset.uuid, name: option.dataset.name }; $('continueUsbVm').disabled = false
    }))
    createIcons({ icons: { Monitor } })
  } catch (error) { $('usbVmList').innerHTML = `<div class="usb-empty error-text">${escapeHtml(error)}</div>` }
}
$('closeUsbVmModal').addEventListener('click', () => $('usbVmModal').classList.add('hidden'))
$('cancelUsbVm').addEventListener('click', () => $('usbVmModal').classList.add('hidden'))
$('usbVmModal').addEventListener('pointerdown', event => { if (event.target === $('usbVmModal')) $('usbVmModal').classList.add('hidden') })
$('continueUsbVm').addEventListener('click', async () => {
  if (!usbVmSelection) return
  const vm = { ...usbVmSelection }; $('usbVmModal').classList.add('hidden')
  if (!selectedTopologyUsb) return
  if (!window.confirm(`${vm.name} needs to be completely powered off before assigning ${selectedTopologyUsb.name}. Continue with the assignment?`)) return
  const selected = { ...selectedTopologyUsb }, result = $('usbTopologyResult')
  result.className = 'notice'; result.innerHTML = `<span class="spinner"></span><div><b>Assigning USB device</b><span>Preparing ${escapeHtml(vm.name)}…</span></div>`
  try {
    const message = await invoke('attach_usb_device', { connection: connection(), vmUuid: vm.uuid, pusbUuid: selected.pusb_uuid })
    result.className = 'notice'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Assignment saved · attachment pending</b><span>${escapeHtml(message)}</span></div>`
    selectedTopologyUsb = null
    await loadUsbTopology(selected.pusb_uuid, true)
  } catch (error) {
    await loadUsbTopology(selected.pusb_uuid)
    result.className = 'notice error usb-assignment-error'; result.innerHTML = usbFailureMarkup(error)
  }
  createIcons({ icons: { CheckCircle2, CircleAlert } })
})
$('navUsb').addEventListener('click', () => {
  closeUsbPassthroughChoice()
  $('usbServerNotice').className = 'notice hidden'
  $('usbServerModal').classList.remove('hidden')
})
$('closeUsbServerModal').addEventListener('click', () => $('usbServerModal').classList.add('hidden'))
$('usbServerModal').addEventListener('pointerdown', event => { if (event.target === $('usbServerModal')) $('usbServerModal').classList.add('hidden') })
document.querySelectorAll('[data-usb-platform]').forEach(button => button.addEventListener('click', () => {
  const platform = button.dataset.usbPlatform
  applySelectedPlatform(platform)
  if (platform === 'xcp') {
    $('usbServerModal').classList.add('hidden')
    openUsbVmSelection()
    return
  }
  const name = platformName(platform)
  $('usbServerNotice').className = 'notice error'
  $('usbServerNotice').innerHTML = `<i data-lucide="circle-alert"></i><div><b>${escapeHtml(name)} selected</b><span>USB passthrough for ${escapeHtml(name)} is not connected yet. HyperBridge will not apply XCP commands to this server.</span></div>`
  createIcons({ icons: { CircleAlert } })
}))
const serverActionLogKey = 'xcpCoreServerActionLog'
function readServerActionLog() {
  try {
    const entries = JSON.parse(localStorage.getItem(serverActionLogKey) || '[]')
    let changed = false
    entries.forEach(entry => {
      if (!entry.scope) {
        entry.scope = /\bVM\b|GPU|OS setup/i.test(entry.action || '') ? 'vm' : 'hypervisor'
        changed = true
      }
      if (/Server is online, but VM restoration failed:.*There were no servers available/i.test(entry.result || '')) {
        entry.result = 'Server restarted successfully. XCP-ng services were still starting; VM restoration will retry automatically.'
        entry.ok = true
        changed = true
      }
    })
    if (changed) localStorage.setItem(serverActionLogKey, JSON.stringify(entries))
    return entries
  } catch { return [] }
}
function renderServerActionLog() {
  const entries = readServerActionLog()
  $('serverActionLogEntries').innerHTML = entries.length ? entries.map(entry => `<div class="server-log-entry ${entry.ok ? 'success' : 'failed'} ${entry.scope === 'vm' ? 'vm-event' : 'hypervisor-event'}"><time>${escapeHtml(entry.time)}</time><b>${escapeHtml(entry.action)}</b><span>${escapeHtml(entry.target)}</span><em>${escapeHtml(entry.result)}</em></div>`).join('') : '<div class="server-log-empty">No server actions recorded yet.</div>'
}
function recordServerAction(action, target, result, ok = true, scope = 'hypervisor') {
  const entries = readServerActionLog()
  const entry = { id: crypto.randomUUID(), time: new Date().toLocaleString(), action, target, result, ok, scope }
  entries.unshift(entry)
  localStorage.setItem(serverActionLogKey, JSON.stringify(entries.slice(0, 100)))
  renderServerActionLog()
  return entry.id
}
function updateServerAction(id, result, ok = true) {
  const entries = readServerActionLog(), entry = entries.find(item => item.id === id)
  if (!entry) return
  entry.time = new Date().toLocaleString(); entry.result = result; entry.ok = ok
  localStorage.setItem(serverActionLogKey, JSON.stringify(entries)); renderServerActionLog()
}
$('saveServerLog').addEventListener('click', async () => {
  const entries = readServerActionLog()
  if (!entries.length) { $('dashboardPowerStatus').textContent = 'There are no server activity records to save.'; return }
  try {
    const path = await save({ defaultPath: `HyperBridge-server-activity-${new Date().toISOString().slice(0,10)}.csv`, filters: [{ name: 'CSV log', extensions: ['csv'] }] })
    if (!path) return
    const quote = value => `"${String(value ?? '').replaceAll('"', '""')}"`
    const csv = ['Timestamp,Action,Machine,Result,Status', ...entries.map(entry => [entry.time, entry.action, entry.target, entry.result, entry.ok ? 'Success' : 'Failed'].map(quote).join(','))].join('\r\n')
    await invoke('save_server_activity_log', { path, content: csv })
    $('dashboardPowerStatus').textContent = `Activity record saved to ${path}`
  } catch (error) { $('dashboardPowerStatus').textContent = `Could not save activity record: ${String(error)}` }
})
$('clearServerLog').addEventListener('click', () => {
  if (!readServerActionLog().length) return
  if (!window.confirm('Clear the entire server activity record?')) return
  localStorage.removeItem(serverActionLogKey); renderServerActionLog(); $('dashboardPowerStatus').textContent = 'Server activity record cleared.'
})
async function monitorHostAvailability() {
  if (hostMonitorBusy) return
  hostMonitorBusy = true
  try {
    if (!$('password').value && !(await hydrateSavedConnection())) {
      monitoredHostOnline = null
      $('serverChip').classList.remove('connected', 'connecting')
      $('headerStatus').textContent = 'SSH sign-in required'
      $('headerHost').textContent = `Reconnect to ${value('host')}`
      return
    }
    const hostname = await invoke('host_status', { connection: connection() })
    hostMonitorFailures = 0
    // Health monitoring is deliberately independent from inventory loading.
    // A host can validly have an empty template/storage/network category, and
    // that must not trigger a full authenticated rediscovery every five seconds.
    if (!connectionAuthenticated) {
      $('serverChip').classList.add('connecting')
      $('headerStatus').textContent = 'Host reachable'
      $('headerHost').textContent = `${value('host')} · reconnecting to XCP services…`
      try {
        const { response } = await connectWithAddressRecovery()
        applyInventoryResponse(response)
        refreshInventoryVmUi()
        connectionAuthenticated = true
        monitoredHostName = response.hostname || hostname || monitoredHostName
      } catch {
        $('serverChip').classList.remove('connected')
        return
      }
    }
    if (monitoredHostOnline === false) {
      if (pendingHostEvent?.offlineObserved) {
       let result = `${hostname || value('host')} is back online.`
       if (pendingHostEvent.action === 'reboot' && pendingHostEvent.hadRunningVms && selectedPlatform === 'xcp') {
        try {
          const resumed = await invoke('resume_host_vms', { connection: connection() })
          result = `Restart complete. ${resumed}`
        } catch { result = 'Server restarted successfully. XCP-ng services are still starting; VM restoration will retry automatically.' }
       }
       updateServerAction(pendingHostEvent.id, result, true)
       pendingHostEvent = null; localStorage.removeItem('xcpCorePendingHostEvent')
      } else recordServerAction('Server online', platformName(), `${hostname || value('host')} is back online and accepting connections.`, true)
      }
    monitoredHostOnline = true
    $('serverChip').classList.remove('connecting'); $('serverChip').classList.add('connected')
    $('headerStatus').textContent = 'Connected'; $('headerHost').textContent = `${monitoredHostName || hostname || platformName()} · ${value('host')}`
  } catch {
    hostMonitorFailures += 1
    // Do not drop a healthy hypervisor because of one busy SSH/XAPI sample.
    // Three consecutive failed probes are required before declaring it offline.
    if (monitoredHostOnline === true && hostMonitorFailures < 3) {
      $('headerStatus').textContent = 'Connection unstable'
      $('headerHost').textContent = `Retrying ${value('host')} · ${hostMonitorFailures}/3`
      return
    }
    if (selectedPlatform === 'xcp' && hostMonitorFailures >= 3 && Date.now() - lastHostRecoveryAttempt >= 30000) {
      try {
        const recovered = await recoverXcpAddress()
        applyInventoryResponse(recovered.response)
        refreshInventoryVmUi()
        connectionAuthenticated = true
        monitoredHostOnline = true
        hostMonitorFailures = 0
        monitoredHostName = recovered.response.hostname || monitoredHostName
        $('serverChip').classList.remove('connecting'); $('serverChip').classList.add('connected')
        $('headerStatus').textContent = recovered.addressChanged ? 'Reconnected' : 'Connected'
        $('headerHost').textContent = `${monitoredHostName || platformName()} · ${value('host')}`
        return
      } catch {}
    }
    if (monitoredHostOnline === true) {
      $('serverChip').classList.remove('connected', 'connecting')
      $('headerStatus').textContent = 'Server offline'; $('headerHost').textContent = `Waiting for ${value('host')} to return…`
    }
    if (pendingHostEvent && !pendingHostEvent.offlineObserved) {
      pendingHostEvent.offlineObserved = true
      localStorage.setItem('xcpCorePendingHostEvent', JSON.stringify(pendingHostEvent))
      updateServerAction(pendingHostEvent.id, pendingHostEvent.action === 'reboot' ? 'Server is offline and restarting…' : 'Server powered off successfully.', true)
      if (pendingHostEvent.action === 'shutdown') { pendingHostEvent = null; localStorage.removeItem('xcpCorePendingHostEvent') }
    }
    monitoredHostOnline = false
  } finally { hostMonitorBusy = false }
}
function powerControlMessage(error) {
  const message = String(error)
  if (/xcp management service|xapi|xen-api|calling connect/i.test(message)) return 'XCP management service is unavailable. Try again in a moment.'
  if (/permission denied|authentication/i.test(message)) return 'Hypervisor sign-in is required.'
  if (/ssh command failed twice|ssh failed|connection refused|connection timed out|connection reset/i.test(message)) return 'Could not contact the hypervisor.'
  if (/host action cancelled/i.test(message)) return 'Power action cancelled.'
  return 'The power action could not be completed.'
}
async function executeDashboardPower(action, label, runningVmCount = 0, confirmedPassword = '', vmOverride = null) {
  const vm = vmOverride || contextVm
  if (!vm || vm.uuid !== 'server') return
  const button = action === 'shutdown' ? $('dashboardPowerOff') : $('dashboardRestart')
  const status = $('dashboardPowerStatus'), old = button.innerHTML
  const confirmedConnection = { ...connection(), password: confirmedPassword }
  button.disabled = true; status.textContent = `${label} requested…`
  try {
    let state
    try {
      state = await invoke('host_power', { connection: confirmedConnection, platform: selectedPlatform, action, forceVms: false })
    } catch (error) {
      const message = String(error)
      if (!message.startsWith('VMS_STILL_RUNNING:')) throw error
      const names = message.slice('VMS_STILL_RUNNING:'.length)
      if (!window.confirm(`These VMs did not shut down normally:\n\n${names}\n\nForce them off and continue ${label.toLowerCase()}?`)) {
        if (action === 'reboot') try { await invoke('clear_host_restart_plan', { connection: confirmedConnection }) } catch {}
        throw new Error('Host action cancelled. The remaining VMs were not forced off.')
      }
      state = await invoke('host_power', { connection: confirmedConnection, platform: selectedPlatform, action, forceVms: true })
    }
    status.textContent = /Restart command sent successfully\. The server connection is closing now\.?/i.test(String(state)) ? '' : state
    const waitingMessage = runningVmCount > 0
      ? (action === 'reboot' ? `${runningVmCount} running VM${runningVmCount === 1 ? '' : 's'} stopped. Waiting for the hypervisor to restart…` : `${runningVmCount} running VM${runningVmCount === 1 ? '' : 's'} stopped. Waiting for the hypervisor to power off…`)
      : (action === 'reboot' ? 'No VMs were running. Waiting for the hypervisor to restart…' : 'No VMs were running. Waiting for the hypervisor to power off…')
    const id = recordServerAction(label, vm.name, waitingMessage, true)
    pendingHostEvent = { id, action, offlineObserved: false, hadRunningVms: runningVmCount > 0 }
    localStorage.setItem('xcpCorePendingHostEvent', JSON.stringify(pendingHostEvent))
  } catch (error) {
    const message = String(error)
    status.textContent = powerControlMessage(message)
    recordServerAction(label, vm.name, message, false)
    if (/ssh|permission denied|authentication/i.test(message)) {
      connectionAuthenticated = false
      $('quickHost').value = value('host'); $('quickPort').value = value('port'); $('quickUsername').value = value('username'); $('quickPassword').value = ''
      $('quickConnect').classList.remove('hidden')
      $('headerStatus').textContent = 'SSH sign-in required'
      $('headerHost').textContent = 'Re-enter the hypervisor credentials, then retry shutdown'
      setTimeout(() => $('quickPassword').focus(), 0)
    }
  }
  finally { button.disabled = false; button.innerHTML = old; createIcons({ icons: { Power, RotateCw } }) }
}
let pendingHostPowerAction = null
function updateHostPowerConfirm() {
  $('confirmHostPower').disabled = !pendingHostPowerAction?.inventoryReady || !$('hostPowerPassword').value
}
function closeHostPowerModal() { $('hostPowerModal').classList.add('hidden'); $('hostPowerPassword').value = ''; pendingHostPowerAction = null }
async function openHostPowerModal(action, label, vmOverride = null) {
  const vm = vmOverride || contextVm
  if (!vm || vm.uuid !== 'server') return
  pendingHostPowerAction = { action, label, runningVmCount: 0, inventoryReady: false, vm }
  $('hostPowerModal').classList.remove('hidden'); $('hostPowerModalTitle').textContent = `${label} ${vm.name}?`
  $('hostPowerPasswordLabel').textContent = `${vm.name} administrator password`
  $('hostPowerPassword').value = ''
  $('hostPowerModalCopy').textContent = `HyperBridge will shut down every running VM shown below before it ${action === 'reboot' ? 'restarts' : 'powers off'} the physical server.`
  $('confirmHostPower').textContent = action === 'reboot' ? 'Shut down VMs and restart' : 'Shut down VMs and power off'
  $('confirmHostPower').disabled = true; $('hostPowerModalResult').className = 'notice hidden'
  $('hostPowerVmList').innerHTML = '<div class="usb-loading"><span class="spinner"></span> Checking running VMs and recovering XAPI if needed…</div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Hypervisor credentials are unavailable. Reconnect to XCP before trying again.')
    const running = await invoke('list_running_vms', { connection: connection() })
    pendingHostPowerAction.runningVmCount = running.length
    $('hostPowerVmList').innerHTML = running.length ? running.map(item => `<div class="delete-vm-option host-power-vm"><i data-lucide="monitor-play"></i><span><b>${escapeHtml(item.name)}</b><small>Running · will be shut down safely</small></span><em>●</em></div>`).join('') : '<div class="server-log-empty">No guest VMs are currently running.</div>'
    $('confirmHostPower').textContent = running.length
      ? (action === 'reboot' ? 'Shut down VMs and restart' : 'Shut down VMs and power off')
      : (action === 'reboot' ? 'Restart hypervisor' : 'Power off hypervisor')
    pendingHostPowerAction.inventoryReady = true
    updateHostPowerConfirm()
    setTimeout(() => $('hostPowerPassword').focus(), 0)
    createIcons({ icons: { MonitorPlay } })
  } catch (error) {
    $('hostPowerVmList').innerHTML = ''
    $('hostPowerModalResult').className = 'notice error'; $('hostPowerModalResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>Could not read running VMs</b><span>${escapeHtml(error)}</span></div>`
    createIcons({ icons: { CircleAlert } })
  }
}
$('closeHostPowerModal').addEventListener('click', closeHostPowerModal)
$('cancelHostPower').addEventListener('click', closeHostPowerModal)
$('hostPowerModal').addEventListener('pointerdown', event => { if (event.target === $('hostPowerModal')) closeHostPowerModal() })
$('hostPowerPassword').addEventListener('input', updateHostPowerConfirm)
$('hostPowerPassword').addEventListener('keydown', event => { if (event.key === 'Enter' && !$('confirmHostPower').disabled) $('confirmHostPower').click() })
$('confirmHostPower').addEventListener('click', () => {
  if (!pendingHostPowerAction) return
  const { action, label, runningVmCount, vm } = pendingHostPowerAction
  const confirmedPassword = $('hostPowerPassword').value
  closeHostPowerModal(); executeDashboardPower(action, label, runningVmCount, confirmedPassword, vm)
})
$('dashboardPowerOff').addEventListener('click', () => openHostPowerModal('shutdown', 'Power off'))
$('dashboardRestart').addEventListener('click', () => openHostPowerModal('reboot', 'Restart'))
renderServerActionLog()
let deleteVmSelection = null
function closeDeleteVmModal() { $('deleteVmModal').classList.add('hidden'); deleteVmSelection = null }
function updateDeleteVmButton() {
  $('confirmDeleteVm').disabled = !deleteVmSelection || $('deleteVmConfirmName').value !== deleteVmSelection.name
}
$('dashboardDeleteVm').addEventListener('click', async () => {
  $('deleteVmModal').classList.remove('hidden'); $('deleteVmResult').className = 'notice hidden'; $('deleteVmConfirmName').value = ''; $('deleteVmConfirmName').disabled = true; $('confirmDeleteVm').disabled = true; deleteVmSelection = null
  $('deleteVmList').innerHTML = '<div class="usb-loading"><span class="spinner"></span> Loading VMs from XCP-ng…</div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Connect to XCP-ng before deleting a VM.')
    const vms = await invoke('list_vms', { connection: connection() })
    let setupVms = []
    try { setupVms = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
    const completedVms = vms.filter(vm => !setupVms.some(setup => setup.uuid === vm.uuid || setup.name === vm.name))
    $('deleteVmList').innerHTML = completedVms.length ? completedVms.map(vm => `<button type="button" class="delete-vm-option" data-uuid="${escapeHtml(vm.uuid)}" data-name="${escapeHtml(vm.name)}"><i data-lucide="monitor"></i><span><b>${escapeHtml(vm.name)}</b><small>${escapeHtml(vm.uuid)}</small></span></button>`).join('') : '<div class="usb-empty">No completed VMs are available to delete. Unfinished machines remain in VM Setup.</div>'
    document.querySelectorAll('.delete-vm-option').forEach(option => option.addEventListener('click', () => {
      document.querySelectorAll('.delete-vm-option').forEach(item => item.classList.remove('selected'))
      option.classList.add('selected'); deleteVmSelection = { uuid: option.dataset.uuid, name: option.dataset.name }
      $('deleteVmConfirmName').disabled = false; $('deleteVmConfirmName').value = ''; $('deleteVmConfirmName').placeholder = option.dataset.name; $('deleteVmConfirmName').focus(); updateDeleteVmButton()
    }))
    createIcons({ icons: { Monitor } })
  } catch (error) { $('deleteVmList').innerHTML = `<div class="usb-empty error-text">${escapeHtml(error)}</div>` }
})
$('deleteVmConfirmName').addEventListener('input', updateDeleteVmButton)
$('closeDeleteVmModal').addEventListener('click', closeDeleteVmModal)
$('cancelDeleteVm').addEventListener('click', closeDeleteVmModal)
$('deleteVmModal').addEventListener('pointerdown', event => { if (event.target === $('deleteVmModal')) closeDeleteVmModal() })
$('confirmDeleteVm').addEventListener('click', async () => {
  if (!deleteVmSelection || $('deleteVmConfirmName').value !== deleteVmSelection.name) return
  const selected = { ...deleteVmSelection }, button = $('confirmDeleteVm')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Deleting permanently'
  try {
    const message = await invoke('delete_vm', { connection: connection(), vmUuid: selected.uuid, vmName: selected.name })
    for (const key of ['xcpCoreVms', 'xcpCoreCompletedVms']) {
      let saved = []; try { saved = JSON.parse(localStorage.getItem(key) || '[]') } catch {}
      localStorage.setItem(key, JSON.stringify(saved.filter(vm => vm.uuid !== selected.uuid && vm.name !== selected.name)))
    }
    localStorage.removeItem(`xcpCoreInstall:${selected.uuid}`)
    document.querySelectorAll(`[data-uuid="${CSS.escape(selected.uuid)}"], [data-name="${CSS.escape(selected.name)}"]`).forEach(item => { if (item.closest('#deleteVmModal')) return; if (item.classList.contains('vm-tab') || item.classList.contains('created-vm-card')) item.remove() })
    if (inventory?.vms) inventory.vms = inventory.vms.filter(vm => vm.uuid !== selected.uuid)
    updateVmCount()
    $('deleteVmList').querySelector(`[data-uuid="${CSS.escape(selected.uuid)}"]`)?.remove()
    $('deleteVmConfirmName').value = ''; $('deleteVmConfirmName').disabled = true; deleteVmSelection = null
    $('deleteVmResult').className = 'notice success'; $('deleteVmResult').innerHTML = `<i data-lucide="check-circle-2"></i><div><b>VM deleted</b><span>${escapeHtml(message)}</span></div>`
    recordServerAction('Delete VM', selected.name, message, true, 'vm')
    createIcons({ icons: { CheckCircle2 } })
  } catch (error) { $('deleteVmResult').className = 'notice error'; $('deleteVmResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>VM was not deleted</b><span>${escapeHtml(error)}</span></div>`; recordServerAction('Delete VM failed', selected.name, String(error), false, 'vm'); updateDeleteVmButton(); createIcons({ icons: { CircleAlert } }) }
  finally { button.innerHTML = 'Delete VM permanently' }
})
$('openRemoteDesktopWeb').addEventListener('click', async () => {
  const vm = contextVm; $('vmContextMenu').classList.add('hidden'); if (!vm) return
  if (!(await hydrateSavedConnection())) {
    $('quickHost').value = value('host'); $('quickPort').value = value('port'); $('quickUsername').value = value('username'); $('quickPassword').value = ''
    $('quickConnect').classList.remove('hidden'); setTimeout(() => $('quickPassword').focus(), 0); return
  }
  const button = $('openRemoteDesktopWeb'), old = button.innerHTML
  button.disabled = true
  try {
    const proxy = await invoke('start_console_proxy', { connection: connection(), vmUuid: vm.uuid, vmName: vm.name })
    await invoke('open_web_console', { websocketPort: proxy.port, vmName: vm.name })
  } catch (error) {
    window.alert(`Could not open the web console: ${String(error)}`)
  } finally { button.disabled = false; button.innerHTML = old; createIcons({ icons: { Monitor } }) }
})
document.addEventListener('pointerdown', event => { if (!$('vmContextMenu').contains(event.target)) $('vmContextMenu').classList.add('hidden') })

let progressContextCard = null
let pendingVmSetupRemoval = null

function closeRemoveVmSetupModal() {
  $('removeVmSetupModal').classList.add('hidden')
  pendingVmSetupRemoval = null
}

function requestVmSetupRemoval(card) {
  if (!card) return
  pendingVmSetupRemoval = card
  const name = card.dataset.name || 'this virtual machine'
  $('removeVmSetupTitle').textContent = `Remove ${name} setup?`
  $('removeVmSetupCopy').textContent = `This removes the unfinished ${name} setup tag from HyperBridge. It does not delete the virtual machine from XCP.`
  $('removeVmSetupModal').classList.remove('hidden')
}

function removeVmSetupCard(card) {
  if (!card) return
  const uuid = card.dataset.uuid, name = card.dataset.name
  let remembered = []
  try { remembered = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
  localStorage.setItem('xcpCoreVms', JSON.stringify(remembered.filter(vm => (!uuid || vm.uuid !== uuid) && vm.name !== name)))
  if (uuid) localStorage.removeItem(`xcpCoreInstall:${uuid}`)
  if (activeDraftCard === card) activeDraftCard = null
  card.remove()
  if (progressContextCard === card) progressContextCard = null
  $('progressContextMenu').classList.add('hidden')
  $('setupModal').classList.add('hidden')
  ;[...$('createdVmList').children].forEach((item, index) => { const number = item.querySelector('.stage-number'); if (number) number.textContent = String(index + 4) })
  syncActiveVmSetupHeader()
}

function addVmSetupRemoveButton(card) {
  if (card.querySelector('.remove-vm-setup')) return
  const remove = document.createElement('span')
  remove.className = 'remove-vm-setup'; remove.textContent = '×'; remove.title = 'Remove from VM setup'; remove.setAttribute('role', 'button'); remove.setAttribute('tabindex', '0'); remove.setAttribute('aria-label', `Remove ${card.dataset.name || 'VM'} from setup`)
  const activate = event => { event.preventDefault(); event.stopPropagation(); requestVmSetupRemoval(card) }
  remove.addEventListener('click', activate)
  remove.addEventListener('keydown', event => { if (event.key === 'Enter' || event.key === ' ') activate(event) })
  card.appendChild(remove)
}

function showProgressContextMenu(event, card) {
  event.preventDefault(); event.stopPropagation(); progressContextCard = card
  document.querySelectorAll('.created-vm-card').forEach(item => item.classList.toggle('active', item === card))
  const menu = $('progressContextMenu'); menu.classList.remove('hidden')
  menu.style.left = `${Math.min(event.clientX, window.innerWidth - 220)}px`
  menu.style.top = `${Math.min(event.clientY, window.innerHeight - 70)}px`
}
$('cancelVmProgress').addEventListener('click', () => {
  const card = progressContextCard
  if (!card) return
  requestVmSetupRemoval(card)
})
$('closeRemoveVmSetup').addEventListener('click', closeRemoveVmSetupModal)
$('cancelRemoveVmSetup').addEventListener('click', closeRemoveVmSetupModal)
$('removeVmSetupModal').addEventListener('pointerdown', event => { if (event.target === $('removeVmSetupModal')) closeRemoveVmSetupModal() })
$('confirmRemoveVmSetup').addEventListener('click', () => {
  const card = pendingVmSetupRemoval
  if (!card) return
  pendingVmSetupRemoval = null
  $('removeVmSetupModal').classList.add('hidden')
  removeVmSetupCard(card)
  openVmSetupLanding()
})
document.addEventListener('pointerdown', event => { if (!$('progressContextMenu').contains(event.target)) $('progressContextMenu').classList.add('hidden') })

function registerVmTab(vm) {
  if (!vm?.uuid || !vm?.name) return
  const existing = [...document.querySelectorAll('.vm-tab')].find(tab => tab.dataset.uuid === vm.uuid || tab.dataset.name === vm.name)
  if (existing) {
    existing.dataset.uuid = vm.uuid
    existing.onclick = () => openRemoteDesktop(vm)
    existing.oncontextmenu = event => showVmContextMenu(event, vm)
  } else {
  const tab = document.createElement('button')
  tab.type = 'button'; tab.className = 'vm-tab'; tab.dataset.uuid = vm.uuid; tab.dataset.name = vm.name; tab.title = `Open ${vm.name} Remote Desktop`
  tab.innerHTML = `<i data-lucide="monitor-play"></i><span>${escapeHtml(vm.name)}</span>`
  tab.onclick = () => openRemoteDesktop(vm)
  tab.oncontextmenu = event => showVmContextMenu(event, vm)
  $('vmTabs').appendChild(tab)
  updateVmCount()
  }
  createIcons({ icons: { MonitorPlay } })
}

function updateVmCount(authoritativeCount = null) {
  // VM totals belong in the ALL VMs dashboard; this card represents the server.
}

function registerVmProgress(vm) {
  if (!vm?.uuid || !vm?.name) return
  let setupCard = [...document.querySelectorAll('.created-vm-card')].find(card => card.dataset.name === vm.name)
  if (!setupCard) {
    setupCard = document.createElement('button')
    setupCard.type = 'button'; setupCard.className = 'created-vm-card'; setupCard.dataset.name = vm.name
    setupCard.innerHTML = `<span class="stage-number"></span><span class="vm-status-dot"></span><b>${escapeHtml(vm.name)}</b><em>Continue setup</em><span class="setup-arrow">→</span>`
    $('createdVmList').appendChild(setupCard)
  }
  setupCard.dataset.uuid = vm.uuid
  addVmSetupRemoveButton(setupCard)
  setupCard.querySelector('.stage-number').textContent = String([...$('createdVmList').children].indexOf(setupCard) + 4)
  setupCard.onclick = () => { markVmSelected(vm); openFinishSetup(vm) }
  setupCard.oncontextmenu = event => showProgressContextMenu(event, setupCard)
  const remembered = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]')
  const withoutOld = remembered.filter(saved => saved.uuid !== vm.uuid && saved.name !== vm.name)
  localStorage.setItem('xcpCoreVms', JSON.stringify([...withoutOld, vm]))
  document.querySelectorAll('.vm-tab').forEach(tab => {
    if (tab.dataset.uuid === vm.uuid || tab.dataset.name === vm.name) tab.remove()
  })
  syncActiveVmSetupHeader()
  createIcons({ icons: { MonitorPlay } })
}

function completeVmSetup(vm) {
  if (!vm?.uuid || !vm?.name) return
  const progress = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]').filter(saved => saved.uuid !== vm.uuid && saved.name !== vm.name)
  localStorage.setItem('xcpCoreVms', JSON.stringify(progress))
  const completed = JSON.parse(localStorage.getItem('xcpCoreCompletedVms') || '[]').filter(saved => saved.uuid !== vm.uuid && saved.name !== vm.name)
  localStorage.setItem('xcpCoreCompletedVms', JSON.stringify([...completed, vm]))
  localStorage.removeItem(`xcpCoreInstall:${vm.uuid}`)
  windowsInstallRunning = false
  const card = [...document.querySelectorAll('.created-vm-card')].find(item => item.dataset.uuid === vm.uuid || item.dataset.name === vm.name)
  card?.remove()
  registerVmTab(vm)
  $('markDesktopReady').classList.add('hidden')
  $('setupChecklistTitle').textContent = 'Finish setup'
  syncVmSetupChecklist(5)
  $('setupVmTask').classList.remove('needs-install')
  $('setupVmTaskDetail').textContent = 'Desktop confirmed and ready'
  syncActiveVmSetupHeader()
}

let activeDraftCard = null
let activeHeaderVmSetup = null

function openPrimaryVmSetup() {
  if (activeDraftCard?.isConnected) { openVmSetupLanding(); return }
  let saved = []
  try { saved = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
  if (saved.length === 1) {
    const remembered = saved[0]
    const vm = inventory?.vms?.find(item => item.uuid === remembered.uuid || item.name === remembered.name) || remembered
    markVmSelected(vm)
    openFinishSetup(vm)
    return
  }
  startNewVmDraft()
}

function syncActiveVmSetupHeader() {
  let saved = []
  try { saved = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch {}
  const draft = activeDraftCard?.isConnected ? { name: activeDraftCard.dataset.name || 'New VM', draft: true } : null
  const entries = [...saved, ...(draft && !saved.some(vm => vm.name === draft.name) ? [draft] : [])]
  const entry = entries.length === 1 ? entries[0] : null
  activeHeaderVmSetup = entry
  $('activeVmSetupHeader').classList.toggle('hidden', !entry)
  if (entry) $('activeVmSetupName').textContent = entry.name || 'New VM'
}

function openVmSetupLanding() {
  stopConsoleDisplayWatchdog()
  clearTimeout(installConsoleReconnectTimer)
  if (activeRfb) { activeRfb.__xcpIntentionalClose = true; activeRfb.disconnect(); activeRfb = null }
  $('finishSetupView').classList.remove('remote-mode')
  $('finishSetupView').dataset.uuid = ''
  $('finishSetupView').dataset.name = 'New Windows VM'
  $('finishSetupView').dataset.os = 'windows'
  document.querySelector('.finish-head .eyebrow').textContent = 'Windows Installation'
  $('finishVmName').textContent = 'New Windows VM'
  $('setupChecklistTitle').textContent = 'VM setup'
  $('setupStartHere').classList.remove('hidden')
  $('setupConnectTask').classList.add('needs-start')
  ;[$('setupConnectTask'), $('setupConfigureTask'), $('setupReviewTask')].forEach(task => task.classList.remove('done'))
  $('setupVmTask').classList.remove('done', 'active')
  $('setupVmTask').classList.remove('needs-install')
  $('setupVmTaskName').textContent = 'Install Windows'
  $('setupVmTaskDetail').textContent = 'Available after the VM is created'
  $('consoleMachineName').textContent = 'New Windows VM'
  $('finishVmState').textContent = 'Begin with Connect'
  $('nativeConsoleScreen').className = 'native-console-screen'
  $('rfbScreen').classList.add('hidden')
  $('installStateBadge').querySelector('span').textContent = 'Not started'
  $('installStage').textContent = 'Windows Installation'
  $('installDetail').textContent = 'Use Start Here on the right to connect to your hypervisor and create the virtual machine.'
  $('installElapsed').textContent = 'Waiting for setup'
  $('markDesktopReady').classList.add('hidden')
  $('powerOnVm').classList.add('hidden')
  $('startFinishVm').classList.add('hidden')
  $('connectDisplay').classList.add('hidden')
  $('sendCtrlAltDel').classList.add('hidden')
  showTool('finish')
}

function startNewVmDraft() {
  if (activeDraftCard?.isConnected) {
    document.querySelectorAll('.created-vm-card').forEach(item => item.classList.toggle('active', item === activeDraftCard))
    openVmSetupLanding()
    return
  }
  const draft = document.createElement('button')
  draft.type = 'button'; draft.className = 'created-vm-card draft-vm-card'; draft.dataset.name = 'New VM'
  draft.innerHTML = `<span class="stage-number">${$('createdVmList').children.length + 4}</span><span class="vm-status-dot"></span><b>New VM</b><em>Getting started</em><span class="setup-arrow">→</span>`
  draft.onclick = () => { document.querySelectorAll('.created-vm-card').forEach(item => item.classList.toggle('active', item === draft)); openVmSetupLanding() }
  draft.oncontextmenu = event => showProgressContextMenu(event, draft)
  addVmSetupRemoveButton(draft)
  $('createdVmList').appendChild(draft)
  activeDraftCard = draft
  $('vmName').value = ''
  syncActiveVmSetupHeader()
  openVmSetupLanding()
}

$('newVmButton').addEventListener('click', startNewVmDraft)
$('resumeActiveVmSetup').addEventListener('click', () => {
  if (!activeHeaderVmSetup) return
  if (activeHeaderVmSetup.draft) openVmSetupLanding()
  else { markVmSelected(activeHeaderVmSetup); openFinishSetup(activeHeaderVmSetup) }
})
$('removeActiveVmSetup').addEventListener('click', event => {
  event.stopPropagation()
  if (!activeHeaderVmSetup) return
  const entry = activeHeaderVmSetup
  const card = [...document.querySelectorAll('.created-vm-card')].find(item => (entry.uuid && item.dataset.uuid === entry.uuid) || item.dataset.name === entry.name)
  if (card) requestVmSetupRemoval(card)
})
$('setupStartHere').addEventListener('click', () => {
  $('setupStartHere').classList.add('hidden')
  openSetupStage(1)
})
$('vmName').addEventListener('input', () => {
  if (!activeDraftCard) return
  const name = value('vmName') || 'New VM'
  activeDraftCard.dataset.name = name
  activeDraftCard.querySelector('b').textContent = name
  syncActiveVmSetupHeader()
})

$('vmTabs').querySelector('.hypervisor-tab').addEventListener('click', () => openVmDashboard({ uuid: 'server', name: platformName(), kind: 'server' }))
$('vmTabs').querySelector('.all-vms-tab').addEventListener('click', () => openVmDashboard({ uuid: 'all', name: 'ALL VMs' }))
$('backToVmSetup').addEventListener('click', () => {
  clearTimeout(installConsoleReconnectTimer)
  stopConsoleDisplayWatchdog()
  if (activeRfb) { activeRfb.__xcpIntentionalClose = true; activeRfb.disconnect(); activeRfb = null }
  showTool('vm')
})
$('connectDisplay').addEventListener('click', connectVmConsole)
$('sendCtrlAltDel').addEventListener('click', () => activeRfb?.sendCtrlAltDel())
async function startVmVerified(uuid) {
  let lastError = null
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      if (!(await hydrateSavedConnection())) throw new Error('Saved XCP-ng credentials could not be loaded. Right-click the connection indicator and reconnect.')
      const current = await invoke('vm_power', { connection: connection(), vmUuid: uuid, action: 'status' })
      if (String(current).toLowerCase() !== 'running') await invoke('vm_power', { connection: connection(), vmUuid: uuid, action: 'start' })
      const verified = await invoke('vm_power', { connection: connection(), vmUuid: uuid, action: 'status' })
      if (String(verified).toLowerCase() === 'running') return verified
      lastError = new Error(`XCP-ng returned power state: ${verified}`)
    } catch (error) { lastError = error }
    if (attempt === 0) await new Promise(resolve => setTimeout(resolve, 900))
  }
  throw lastError || new Error('The VM did not start.')
}
$('powerOnVm').addEventListener('click', async () => {
  const button = $('powerOnVm'), uuid = $('finishSetupView').dataset.uuid
  button.disabled = true; button.classList.add('starting'); button.querySelector('b').textContent = 'Starting…'; $('finishVmState').textContent = 'Powering on virtual machine…'
  try {
    await startVmVerified(uuid)
    button.classList.add('hidden'); button.classList.remove('starting'); button.querySelector('b').textContent = 'Power On'; $('nativeConsoleScreen').classList.remove('vm-halted'); $('installStage').textContent = 'Virtual machine is starting'; $('installDetail').textContent = 'Waiting for the display endpoint…'
    setTimeout(connectVmConsole, 2200)
  } catch (error) { $('finishVmState').textContent = String(error); button.classList.remove('starting'); button.querySelector('b').textContent = 'Try Power On Again' }
  finally { button.disabled = false }
})
$('markDesktopReady').addEventListener('click', () => {
  $('osInstalledResult').className = 'notice hidden'; $('osInstalledResult').textContent = ''
  $('osInstalledModal').classList.remove('hidden')
})
const closeOsInstalledModal = () => $('osInstalledModal').classList.add('hidden')
$('closeOsInstalledModal').addEventListener('click', closeOsInstalledModal)
$('cancelOsInstalled').addEventListener('click', closeOsInstalledModal)
$('osInstalledModal').addEventListener('pointerdown', event => { if (event.target === $('osInstalledModal')) closeOsInstalledModal() })
$('confirmOsInstalled').addEventListener('click', async () => {
  const button = $('confirmOsInstalled'), result = $('osInstalledResult'), vm = { uuid: $('finishSetupView').dataset.uuid, name: $('finishSetupView').dataset.name, os: $('finishSetupView').dataset.os }
  if (!vm.uuid || !vm.name) { result.className = 'notice error'; result.textContent = 'The selected VM is missing its identity. Reopen the VM setup card and try again.'; return }
  button.disabled = true; button.textContent = 'Finalizing disk boot…'
  result.className = 'notice'; result.innerHTML = '<span class="spinner"></span><div><b>Confirming the installed operating system</b><span>Checking the system disk and removing installer media…</span></div>'
  try {
    if (!(await hydrateSavedConnection())) throw new Error('Hypervisor credentials are unavailable. Reconnect to XCP and try again.')
    const message = await invoke('finalize_vm_install', { connection: connection(), vmUuid: vm.uuid })
    completeVmSetup(vm); closeOsInstalledModal(); recordServerAction('OS setup confirmed', vm.name, message, true, 'vm')
  } catch (error) {
    const message = String(error)
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Could not complete VM setup</b><span>${escapeHtml(message)}</span></div>`
    recordServerAction('OS setup confirmation failed', vm.name, message, false, 'vm'); createIcons({ icons: { CircleAlert } })
  }
  finally { button.disabled = false; button.textContent = 'Create VM tab' }
})
let windowsInstallAccount = null
let installTimer = null
function openWindowsInstallAccount() {
  $('windowsInstallModal').classList.remove('hidden')
  $('installModalError').classList.add('hidden')
  setTimeout(() => $('windowsUsername').focus(), 0)
}
function beginInstallTimer() {
  clearInterval(installTimer)
  const started = Date.now()
  const update = () => { const seconds = Math.floor((Date.now() - started) / 1000); $('installElapsed').textContent = `VM active for ${Math.floor(seconds / 60)}m ${String(seconds % 60).padStart(2, '0')}s` }
  update(); installTimer = setInterval(update, 1000)
}
$('startFinishVm').addEventListener('click', async () => {
  if ($('finishSetupView').dataset.os !== 'windows') {
    const button = $('startFinishVm'), uuid = $('finishSetupView').dataset.uuid, os = installOsFor({ os: $('finishSetupView').dataset.os, name: $('finishVmName').textContent })
    button.disabled = true; $('installStateBadge').querySelector('span').textContent = 'Starting'; $('installStage').textContent = `Starting ${os.label} installer`; $('installDetail').textContent = 'HyperBridge is checking XCP-ng storage, starting the VM, and opening its live display.'; $('installElapsed').textContent = 'Checking host…'
    try {
      await startVmVerified(uuid)
      localStorage.setItem(`xcpCoreInstall:${uuid}`, 'running'); windowsInstallRunning = true; $('installStateBadge').querySelector('span').textContent = 'Installing'; beginInstallTimer(); setTimeout(connectVmConsole, 1500)
    } catch (error) {
      const message = String(error), hostRestartRequired = /virtual-disk service|storage backend|restart the XCP-ng host/i.test(message)
      $('finishVmState').textContent = message
      $('installStateBadge').querySelector('span').textContent = hostRestartRequired ? 'Host blocked' : 'Stopped'
      $('installStage').textContent = hostRestartRequired ? 'XCP-ng host restart required' : `${os.label} installer did not start`
      $('installDetail').textContent = message
      $('installElapsed').textContent = hostRestartRequired ? 'VM preserved · waiting for host restart' : 'Start request failed'
    }
    finally { button.disabled = false }
    return
  }
  openWindowsInstallAccount()
})
$('setupVmTask').addEventListener('click', () => {
  if ($('finishSetupView').dataset.os === 'windows' && !windowsInstallRunning && !$('finishSetupView').classList.contains('hidden')) openWindowsInstallAccount()
})
const closeInstallModal = () => $('windowsInstallModal').classList.add('hidden')
$('closeInstallModal').addEventListener('click', closeInstallModal)
$('cancelInstallModal').addEventListener('click', closeInstallModal)
$('windowsInstallModal').addEventListener('pointerdown', event => { if (event.target === $('windowsInstallModal')) closeInstallModal() })
function wirePasswordEye(buttonId, inputId) {
  $(buttonId).addEventListener('click', () => {
    const input = $(inputId), show = input.type === 'password'
    input.type = show ? 'text' : 'password'
    $(buttonId).setAttribute('aria-label', show ? 'Hide password' : 'Show password')
    $(buttonId).innerHTML = `<i data-lucide="${show ? 'eye-off' : 'eye'}"></i>`
    createIcons({ icons: { Eye, EyeOff } })
  })
}
wirePasswordEye('toggleWindowsPassword', 'windowsPassword')
wirePasswordEye('toggleWindowsPasswordConfirm', 'windowsPasswordConfirm')
$('confirmWindowsInstall').addEventListener('click', async () => {
  const username = value('windowsUsername'), computerName = value('windowsComputerName').toUpperCase(), password = $('windowsPassword').value, confirmation = $('windowsPasswordConfirm').value
  const modalError = $('installModalError')
  if (!username || !computerName || !password) { modalError.textContent = 'Enter the username, computer name, and password.'; modalError.classList.remove('hidden'); return }
  if (password !== confirmation) { modalError.textContent = 'The two Windows passwords do not match.'; modalError.classList.remove('hidden'); return }
  if (!/^[A-Z0-9-]{1,15}$/.test(computerName)) { modalError.textContent = 'Computer name must use 1–15 letters, numbers, or hyphens.'; modalError.classList.remove('hidden'); return }
  modalError.classList.add('hidden')
  windowsInstallAccount = { username, computerName, password }
  const button = $('confirmWindowsInstall'), state = $('finishVmState'), uuid = $('finishSetupView').dataset.uuid
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Preparing'; state.textContent = 'Contacting XCP-ng…'
  $('nativeConsoleScreen').className = 'native-console-screen starting'; $('installStateBadge').querySelector('span').textContent = 'Starting'; $('installStage').textContent = 'Starting virtual machine'; $('installDetail').textContent = 'HyperBridge is asking the host to boot the Windows installer.'; $('installElapsed').textContent = 'Please wait…'
  autoBootWindowsInstaller = true
  try {
    const installState = await invoke('install_windows_unattended', { connection: connection(), vmUuid: uuid, vmName: $('finishVmName').textContent, username, password, computerName })
    state.textContent = installState
    windowsInstallRunning = true
    localStorage.setItem(`xcpCoreInstall:${uuid}`, 'running')
    $('markDesktopReady').classList.remove('hidden')
    $('nativeConsoleScreen').className = 'native-console-screen installing'; $('installStateBadge').querySelector('span').textContent = 'Installing'; $('installStage').textContent = 'Windows unattended setup is running'; $('installDetail').textContent = `Answer media is attached for ${username}. Windows will partition the virtual disk, install Windows 11 Pro, create the account, and enable Remote Desktop.`; beginInstallTimer()
    closeInstallModal()
    setTimeout(connectVmConsole, 0)
  } catch (error) { autoBootWindowsInstaller = false; clearInterval(installTimer); const message=String(error); state.textContent = message; modalError.textContent = message; modalError.classList.remove('hidden'); $('nativeConsoleScreen').className = 'native-console-screen install-failed'; $('installStateBadge').querySelector('span').textContent = 'Stopped'; $('installStage').textContent = 'Windows installation did not start'; $('installDetail').textContent = 'Correct the error shown in the install window, then try again.'; $('installElapsed').textContent = 'Start request failed' }
  finally { button.disabled = false; button.textContent = 'Begin unattended install' }
})

let rememberedVms
try { rememberedVms = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]') } catch { rememberedVms = [] }
let completedVms
try { completedVms = JSON.parse(localStorage.getItem('xcpCoreCompletedVms') || '[]') } catch { completedVms = [] }
// Repair the one VM that the retired recovery shortcut promoted before Windows finished.
if (!localStorage.getItem('xcpCoreCompletionGuardV2')) {
  const premature = completedVms.find(vm => vm.name === 'Windows 11 AI')
  if (premature) {
    completedVms = completedVms.filter(vm => vm.uuid !== premature.uuid && vm.name !== premature.name)
    rememberedVms = [...rememberedVms.filter(vm => vm.uuid !== premature.uuid && vm.name !== premature.name), premature]
    localStorage.setItem('xcpCoreCompletedVms', JSON.stringify(completedVms))
    localStorage.setItem('xcpCoreVms', JSON.stringify(rememberedVms))
  }
  localStorage.setItem('xcpCoreCompletionGuardV2', 'true')
}
// Windows 11 AI v2 reached the UEFI shell, so it is not an installed VM yet.
if (!localStorage.getItem('xcpCoreWindows11AiV2ReturnedToSetup')) {
  const incomplete = completedVms.find(vm => String(vm.name).replace(/[^a-z0-9]/gi, '').toLowerCase() === 'windows11aiv2')
  if (incomplete) {
    completedVms = completedVms.filter(vm => vm.uuid !== incomplete.uuid && vm.name !== incomplete.name)
    rememberedVms = [...rememberedVms.filter(vm => vm.uuid !== incomplete.uuid && vm.name !== incomplete.name), incomplete]
    localStorage.setItem('xcpCoreCompletedVms', JSON.stringify(completedVms))
    localStorage.setItem('xcpCoreVms', JSON.stringify(rememberedVms))
  }
  localStorage.setItem('xcpCoreWindows11AiV2ReturnedToSetup', 'true')
}
completedVms.forEach(registerVmTab)
rememberedVms.forEach(registerVmProgress)
updateVmCount()

$('prepareDriver').addEventListener('click', async () => {
  const button=$('prepareDriver'),result=$('driverResult');button.disabled=true;button.innerHTML='<span class="spinner"></span> Preparing USB';result.className='notice hidden'
  try { const response=await invoke('install_godlike_driver'); result.className='notice success';result.innerHTML=`<i data-lucide="check-circle-2"></i><div><b>Ventoy USB is ready</b><span>${escapeHtml(response)}</span></div>` }
  catch(error){result.className='notice error';result.innerHTML=`<i data-lucide="circle-alert"></i><div><b>Could not prepare USB</b><span>${escapeHtml(error)}</span></div>`}
  finally{button.disabled=false;button.innerHTML='<i data-lucide="hard-drive"></i> Put x7 on USB';createIcons({icons:{HardDrive,CheckCircle2,CircleAlert}})}
})

document.querySelectorAll('.copy-command').forEach(button=>button.addEventListener('click',async()=>{await navigator.clipboard.writeText(button.dataset.copy);const old=button.textContent;button.textContent='Copied';setTimeout(()=>button.textContent=old,900)}))

function connection() { return { host: value('host'), port: Number(value('port')), username: value('username'), password: $('password').value, expected_fingerprint: fingerprint } }

function isRemoteComputerPlatform() { return ['individual', 'pxe', 'fire-tv'].includes(selectedPlatform) }
function platformName(platform = selectedPlatform) { return ({ xcp: 'XCP', proxmox: 'Proxmox', truenas: 'TrueNAS', virtualbox: 'VirtualBox', individual: 'Remote PC', pxe: 'UEFI iPXE Server', 'fire-tv': 'Fire TV' })[platform] || 'XCP' }
function applySelectedPlatform(platform) {
  $('navPxeWorkbench').classList.toggle('hidden', platform !== 'pxe' || !pxeWorkbenchAdded)
  selectedPlatform = platform
  $('serverChip').classList.toggle('hidden', platform === 'fire-tv')
  localStorage.setItem('xcpCoreSelectedPlatform', platform)
  const name = platformName(platform)
  $('setupHypervisorTitle').textContent = `Your ${name}`
  const option = document.querySelector(`#serverPickerMenu [data-platform="${platform}"]`)
  const logo = option?.querySelector('.platform-logo')
  $('selectedPlatformLogo').replaceWith(logo ? logo.cloneNode(true) : $('selectedPlatformLogo'))
  const selectedLogo = document.querySelector('#serverPickerButton .platform-logo')
  selectedLogo.id = 'selectedPlatformLogo'
  selectedLogo.classList.add('platform-logo')
  $('selectedPlatformName').textContent = name
  const navLogo = logo ? logo.cloneNode(true) : $('navPlatformLogo')
  $('navPlatformLogo').replaceWith(navLogo)
  navLogo.id = 'navPlatformLogo'
  navLogo.classList.add('platform-logo')
  $('navPlatformName').textContent = name
  const tabLogo = logo ? logo.cloneNode(true) : $('hypervisorTabLogo')
  $('hypervisorTabLogo').replaceWith(tabLogo)
  tabLogo.id = 'hypervisorTabLogo'
  tabLogo.classList.add('platform-logo')
  tabLogo.setAttribute('alt', `${name} logo`)
  $('navUsbMap').classList.toggle('hidden', platform !== 'xcp')
  $('navGpu').classList.toggle('hidden', platform !== 'xcp')
  $('quickConnectTitle').textContent = `Connect to ${name}`
}
applySelectedPlatform(selectedPlatform)
document.querySelectorAll('[data-computer-tab]').forEach(tab => tab.addEventListener('click', () => {
  openVmDashboard({ uuid: tab.dataset.computerTab, name: 'Remote PC' })
}))
openVmDashboard({ uuid: 'server', name: platformName(), kind: 'server' })
$('serverPickerButton').addEventListener('click', event => {
  event.stopPropagation()
  const open = $('serverPickerMenu').classList.toggle('hidden') === false
  $('serverPickerButton').setAttribute('aria-expanded', String(open))
})
document.querySelectorAll('#serverPickerMenu [data-platform]').forEach(option => option.addEventListener('click', () => {
  const changed = option.dataset.platform
  applySelectedPlatform(changed)
  connectionAuthenticated = false
  $('serverPickerMenu').classList.add('hidden'); $('serverPickerButton').setAttribute('aria-expanded', 'false')
  $('serverChip').classList.remove('connected', 'connecting')
  $('headerStatus').textContent = 'Not connected'
  $('headerHost').textContent = `Right-click to connect to ${platformName()}`
  openVmDashboard({ uuid: 'server', name: platformName(), kind: 'server' })
}))
document.addEventListener('pointerdown', event => { if (!$('serverPicker').contains(event.target)) { $('serverPickerMenu').classList.add('hidden'); $('serverPickerButton').setAttribute('aria-expanded', 'false') } })

function fillSelect(id, items, preferred = '') {
  const select = $(id)
  select.innerHTML = items.map(item => `<option value="${escapeHtml(item.uuid)}" ${item.name.toLowerCase().includes(preferred) ? 'selected' : ''}>${escapeHtml(item.name)}</option>`).join('')
}

function refreshUserVmOptions() {
  const saved = JSON.parse(localStorage.getItem('xcpCoreVms') || '[]')
  const finished = JSON.parse(localStorage.getItem('xcpCoreCompletedVms') || '[]')
  const choices = [...(inventory?.vms || []), ...saved, ...finished]
  const unique = choices.filter((vm, index) => vm?.uuid && choices.findIndex(other => other.uuid === vm.uuid) === index)
  $('userVm').innerHTML = unique.length
    ? unique.map(vm => `<option value="${escapeHtml(vm.uuid)}">${escapeHtml(vm.name)}</option>`).join('')
    : '<option value="">Connect to XCP-ng to load VMs</option>'
}

$('guestUserForm').addEventListener('submit', async event => {
  event.preventDefault()
  const button = $('createGuestUser'), result = $('guestUserResult')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Creating user'; result.className = 'notice hidden'
  const selectedVm = $('userVm').selectedOptions[0]
  try {
    const response = await invoke('create_guest_user', { config: {
      vm_uuid: value('userVm'), vm_name: selectedVm?.textContent || '', os: value('userOs'),
      guest_host: value('guestHost'), guest_port: Number(value('guestPort')), admin_username: value('guestAdmin'),
      admin_password: $('guestAdminPassword').value, username: value('newGuestUsername'), password: $('newGuestPassword').value,
      administrator: $('newGuestAdmin').checked
    } })
    result.className = 'notice success'; result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>User created in ${escapeHtml(selectedVm?.textContent || 'the VM')}</b><span>${escapeHtml(response)}</span></div>`
    $('newGuestUsername').value = ''; $('newGuestPassword').value = ''
  } catch (error) {
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>User was not created</b><span>${escapeHtml(error)}</span></div>`
  } finally {
    button.disabled = false; button.innerHTML = '<i data-lucide="users"></i> Create user in selected VM'; createIcons({ icons: { Users, CheckCircle2, CircleAlert } })
  }
})

$('togglePassword').addEventListener('click', () => { $('password').type = $('password').type === 'password' ? 'text' : 'password' })

function showQuickConnectionEditor() {
  $('quickHost').value = value('host'); $('quickPort').value = value('port'); $('quickUsername').value = value('username'); $('quickPassword').value = $('password').value
  $('quickConnect').classList.remove('hidden'); setTimeout(() => $('quickPassword').focus(), 0)
}

$('serverChip').addEventListener('contextmenu', async event => {
  event.preventDefault()
  if ($('serverChip').classList.contains('connecting')) return
  if ($('serverChip').classList.contains('connected')) {
    showQuickConnectionEditor()
    return
  }
  if (!(await hydrateSavedConnection(true))) {
    showQuickConnectionEditor()
    return
  }
  reconnectFromServerChip = true
  $('serverChip').classList.add('connecting'); $('headerStatus').textContent = 'Connecting…'; $('headerHost').textContent = value('host')
  $('testConnection').click()
})
$('closeQuickConnect').addEventListener('click', () => $('quickConnect').classList.add('hidden'))
document.addEventListener('pointerdown', event => { if (!$('quickConnect').classList.contains('hidden') && !$('quickConnect').contains(event.target) && !$('serverChip').contains(event.target)) $('quickConnect').classList.add('hidden') })
$('quickConnectButton').addEventListener('click', () => {
  $('host').value = $('quickHost').value.trim(); $('port').value = $('quickPort').value; $('username').value = $('quickUsername').value.trim(); $('password').value = $('quickPassword').value
  $('quickConnectButton').textContent = 'Connecting…'; $('testConnection').click()
})

async function applyLiveResourceLimits() {
  if (selectedPlatform !== 'xcp') return
  Object.entries({ cpu: ['32', '1', '1'], memory: ['128', '2', '2'], disk: ['2048', '8', '8'] }).forEach(([id, [maximum, minimum, step]]) => { const slider = $(id); slider.max = maximum; slider.min = minimum; slider.step = step })
  const stats = await invoke('dashboard_stats', { connection: connection(), vmUuid: 'all', vmName: 'ALL VMs', vmAddress: '', guestUsername: '', allVms: true })
  const gib = 1024 * 1024 * 1024
  const availableMemory = Math.floor(Number(stats.ram_total) / gib)
  const availableDisk = Math.floor((Number(stats.storage_total) - Number(stats.storage_used)) / gib)
  const limits = []
  if (Number(stats.cpu_count) >= 1) limits.push(['cpu', Number(stats.cpu_count), 1, 'cpuLimit', `${stats.cpu_count} logical CPUs available`])
  if (availableMemory >= 2) limits.push(['memory', availableMemory, 2, 'memoryLimit', `${availableMemory} GB host capacity`])
  else $('memoryLimit').textContent = 'Host capacity unavailable — using safe default'
  if (availableDisk >= 1) limits.push(['disk', availableDisk, availableDisk >= 8 ? 8 : 1, 'diskLimit', `${availableDisk} GB currently free`])
  for (const [id, maximum, step, labelId, labelText] of limits) {
    const slider = $(id)
    slider.max = String(maximum)
    slider.step = String(step)
    slider.min = String(Math.min(Number(slider.min), maximum))
    if (Number(slider.value) > maximum) slider.value = String(maximum)
    $(labelId).textContent = labelText
    slider.dispatchEvent(new Event('input'))
  }
}

$('testConnection').addEventListener('click', async () => {
  const button = $('testConnection'); const result = $('connectionResult')
  button.disabled = true; button.innerHTML = '<span class="spinner"></span> Connecting'; result.className = 'notice hidden'
  try {
    const { response, recovered } = await connectWithAddressRecovery()
     applyInventoryResponse(response)
     let credentialsSaved = true
     try { await invoke('save_connection', { connection: connection() }) } catch { credentialsSaved = false }
     try { await applyLiveResourceLimits() } catch (limitError) { console.warn('Could not load live VM resource limits', limitError) }
      refreshInventoryVmUi()
     monitoredHostOnline = true
     hostMonitorFailures = 0
      connectionAuthenticated = true
      $('setupStartHere').classList.add('hidden')
      syncVmSetupChecklist(2)
      $('serverChip').classList.remove('connecting'); $('serverChip').classList.add('connected'); $('headerStatus').textContent = 'Connected'; $('headerHost').textContent = `${response.hostname || value('host')} · ${value('host')}${credentialsSaved ? '' : ' · password not saved'}`
     $('quickConnect').classList.add('hidden')
    result.className = 'notice success'; result.innerHTML = `<i data-lucide="check-circle-2"></i><div><b>${recovered ? 'XCP found at its new address' : 'Connected to'} ${escapeHtml(response.hostname)}</b><span>${recovered ? `Saved ${escapeHtml(value('host'))} automatically · ` : ''}Host key ${escapeHtml(fingerprint)}</span></div>`
    $('toConfigure').disabled = false
    completePendingUsbControllerAssignments().catch(error => console.warn('Pending USB controller assignment was not completed', error))
  } catch (error) {
     connectionAuthenticated = false
     $('serverChip').classList.remove('connected','connecting'); $('headerStatus').textContent = 'Not connected'; $('headerHost').textContent = 'Right-click to connect'
    result.className = 'notice error'; result.innerHTML = `<i data-lucide="circle-alert"></i><div><b>Connection failed</b><span>${escapeHtml(error)}</span></div>`
    if (reconnectFromServerChip) showQuickConnectionEditor()
   } finally { reconnectFromServerChip = false; button.disabled = false; button.textContent = 'Test connection'; $('quickConnectButton').textContent = 'Connect'; createIcons({ icons: { CheckCircle2, CircleAlert } }) }
})

$('toConfigure').addEventListener('click', () => showStep(2))
document.querySelectorAll('[data-back]').forEach(b => b.addEventListener('click', () => showStep(Number(b.dataset.back))))

$('selectIso').addEventListener('click', async () => {
  const selected = await open({ multiple: false, directory: false, filters: [{ name: 'ISO images', extensions: ['iso'] }] })
  if (selected) { $('iso').value = selected; $('isoName').textContent = selected.split(/[\\/]/).pop(); $('isoPath').textContent = selected; $('isoPicker').classList.add('selected') }
})

const resourceSliders = [
  ['cpu', 'cpuOut', value => value],
  ['memory', 'memoryOut', value => `${value} GB`],
  ['disk', 'diskOut', value => `${value} GB`]
]

resourceSliders.forEach(([inputId, outputId, format]) => {
  const slider = $(inputId)
  const updateOutput = () => { $(outputId).textContent = format(slider.value) }
  slider.addEventListener('input', updateOutput)
  slider.addEventListener('change', updateOutput)
  updateOutput()
})

function validateConfigure() {
  for (const id of ['iso','vmName','template','storage','network']) if (!$(id).value) { $(id === 'iso' ? 'isoPicker' : id).classList.add('invalid'); return false }
  return true
}

$('toReview').addEventListener('click', () => {
  if (!validateConfigure()) return
  const label = (id) => $(id).selectedOptions[0]?.textContent || '—'
  const rows = [
    ['Virtual machine', value('vmName'), 'box'], ['Installer', $('isoName').textContent, 'disc-3'], ['Template', label('template'), 'settings'],
    ['Compute', `${value('cpu')} vCPU · ${value('memory')} GB RAM`, 'cpu'], ['System disk', `${value('disk')} GB`, 'hard-drive'],
    ['Storage', label('storage'), 'hard-drive'], ['Network', label('network'), 'network'], ['Firmware', `${value('firmware').toUpperCase()} · ${$('secureBoot').checked ? 'Secure Boot' : 'Standard'}`, 'shield-check']
  ]
  $('review').innerHTML = rows.map(([k,v,icon]) => `<div class="review-item"><i data-lucide="${icon}"></i><div><span>${escapeHtml(k)}</span><b>${escapeHtml(v)}</b></div></div>`).join('')
  createIcons({ icons: { Box, Disc3, Settings, Cpu, HardDrive, Network, ShieldCheck } }); showStep(3)
})

$('confirmDeploy').addEventListener('change', e => {
  $('deploy').disabled = !e.target.checked
})

listen('transfer-progress', event => {
  const { percent, message } = event.payload
  $('progressPct').textContent = `${percent}%`; $('progressBar').style.width = `${percent}%`; $('progressMessage').textContent = message
  $('reviewDeploymentStatus').classList.remove('hidden'); $('reviewDeploymentPct').textContent = `${percent}%`; $('reviewDeploymentBar').style.width = `${percent}%`; $('reviewDeploymentMessage').textContent = message
  if (percent >= 94 && percent < 100) $('progressTitle').textContent = 'Starting virtual machine'
})

$('vmForm').addEventListener('submit', async e => {
  e.preventDefault(); if (!$('confirmDeploy').checked) return
  syncVmSetupChecklist(3)
  $('progressPanel').classList.add('hidden'); $('reviewDeploymentResult').className = 'notice hidden'; $('reviewDeploymentStatus').classList.remove('hidden'); $('reviewDeploymentPct').textContent = '0%'; $('reviewDeploymentBar').style.width = '0%'; $('reviewDeploymentMessage').textContent = 'Preparing virtual machine…'; $('deploy').disabled = true; $('deploy').innerHTML = '<span class="spinner"></span> Creating VM'
  const config = {
    connection: connection(), iso_path: $('iso').value, vm_name: value('vmName'), template_uuid: value('template'), storage_uuid: value('storage'),
    network_uuid: value('network'), firmware: value('firmware'), vcpus: Number(value('cpu')), memory_gib: Number(value('memory')),
    disk_gib: Number(value('disk')), auto_start: $('autoStart').checked, secure_boot: $('secureBoot').checked, vtpm: $('vtpm').checked
  }
  try {
    const response = await invoke('provision_vm', { config })
    const installerName = $('isoName').textContent || config.iso_path
    const createdVm = { uuid: response.vm_uuid, name: response.vm_name, os: installOsFor({ name: response.vm_name, iso: installerName }).key, iso: installerName }
    const installedOs = installOsFor(createdVm)
    $('progressTitle').textContent = 'Virtual machine created'; $('progressPct').textContent = '100%'; $('progressBar').style.width = '100%'
    $('progressMessage').textContent = `The ${installedOs.label} installer is ready in the VM console.`
     $('deploymentResult').className = 'notice success'; $('deploymentResult').innerHTML = `<i data-lucide="check-circle-2"></i><div><b>${escapeHtml(response.vm_name)} is ${response.started ? 'running' : 'ready'}</b><span>VM UUID: ${escapeHtml(response.vm_uuid)}</span></div>`
     $('reviewDeploymentPct').textContent = '100%'; $('reviewDeploymentBar').style.width = '100%'; $('reviewDeploymentMessage').textContent = `${installedOs.label} installation is ready`
     if (activeDraftCard) { activeDraftCard.remove(); activeDraftCard = null }
     registerVmProgress(createdVm)
     $('deploy').innerHTML = '<i data-lucide="rocket"></i> Create VM'
     $('setupModal').classList.add('hidden')
     openFinishSetup(createdVm, true)
  } catch (error) {
    $('progressTitle').textContent = 'Deployment stopped'; $('deploymentResult').className = 'notice error'; $('deploymentResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>No VM was started</b><span>${escapeHtml(error)}</span></div>`
    $('reviewDeploymentStatus').classList.add('hidden'); $('reviewDeploymentResult').className = 'notice error'; $('reviewDeploymentResult').innerHTML = `<i data-lucide="circle-alert"></i><div><b>No VM was started</b><span>${escapeHtml(error)}</span></div>`
    $('deploy').disabled = !$('confirmDeploy').checked
    $('deploy').innerHTML = '<i data-lucide="rocket"></i> Create VM'
  }
  createIcons({ icons: { CheckCircle2, CircleAlert } })
})

async function restoreSavedConnection() {
  try {
    const saved = await invoke('load_connection')
    if (!saved?.password) return
    $('host').value = saved.host; $('port').value = saved.port; $('username').value = saved.username; $('password').value = saved.password; fingerprint = saved.expected_fingerprint || ''
    $('quickHost').value = saved.host; $('quickPort').value = saved.port; $('quickUsername').value = saved.username; $('quickPassword').value = saved.password
    $('serverChip').classList.add('connecting'); $('headerStatus').textContent = 'Connecting…'; $('headerHost').textContent = saved.host
    $('testConnection').click()
  } catch {
    $('serverChip').classList.remove('connecting'); $('headerStatus').textContent = 'Not connected'; $('headerHost').textContent = 'Right-click to connect'
  }
}

restoreSavedConnection()
setInterval(monitorHostAvailability, 5000)
