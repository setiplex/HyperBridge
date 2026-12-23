$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Trellis-2-Windows'
$Package = Join-Path $Root 'trellis2-windows.zip'
$Runtime = Join-Path $Root 'runtime'
$MetadataPath = Join-Path $Root 'installation.json'
$Desktop = [Environment]::GetFolderPath('Desktop')
$lanIp = Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } | Sort-Object InterfaceMetric | ForEach-Object { $_.IPv4Address.IPAddress } | Select-Object -First 1
if (-not $lanIp) { throw 'The VM LAN IPv4 address could not be determined.' }
$RigSetup = Join-Path $Desktop 'Rig Setup'
$DesktopShortcut = Join-Path $RigSetup 'Trellis 2 Windows.lnk'
$WebLauncher = Join-Path $Root 'Start-Trellis-2-Windows.ps1'
New-Item -ItemType Directory -Force -Path $Root | Out-Null
New-Item -ItemType Directory -Force -Path $RigSetup | Out-Null

Write-Output 'OmniRig · Trellis 2 Windows installer'
Write-Output 'Checking whether Trellis 2 Windows is already installed...'
$launcher = Get-ChildItem -LiteralPath $Runtime -Filter 'run-gradio.bat' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
$installation = if (Test-Path -LiteralPath $MetadataPath) {
    try { Get-Content -LiteralPath $MetadataPath -Raw | ConvertFrom-Json } catch { $null }
}
$AlreadyInstalled = [bool]($launcher -and $installation -and $installation.source -eq 'IgorAherne/TRELLIS.2-stableprojectorz')

Write-Output 'Checking the NVIDIA driver and assigned GPU...'
if (-not (Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue)) {
    throw 'An NVIDIA CUDA GPU was not detected. Install the NVIDIA driver before running Trellis 2 Windows.'
}
$gpuMemory = (& nvidia-smi.exe --query-gpu=memory.total --format=csv,noheader,nounits 2>$null | Select-Object -First 1) -as [int]
if (-not $gpuMemory -or $gpuMemory -lt 8192) {
    throw 'Trellis 2 Windows requires an NVIDIA GPU with at least 8 GB of VRAM.'
}
if (-not $launcher) {
    $freeBytes = (Get-PSDrive -Name C).Free
    $freeGb = [math]::Floor($freeBytes / 1GB)
    Write-Output "Checking storage: $freeGb GB free; 80 GB required..."
    if ($freeBytes -lt 80GB) {
        throw "Trellis 2 Windows requires 80 GB of free space on drive C:, but only $freeGb GB is available. Nothing was downloaded or changed."
    }
}

function Download-File([string]$Uri, [string]$Destination) {
    if ((Test-Path -LiteralPath $Destination) -and (Get-Item -LiteralPath $Destination).Length -gt 700MB) {
        Write-Output "Preserving $([IO.Path]::GetFileName($Destination))"
        return
    }
    $temporary = "$Destination.download"
    Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
    Write-Output "Downloading $([IO.Path]::GetFileName($Destination))"
    try {
        Start-BitsTransfer -Source $Uri -Destination $temporary -DisplayName 'OmniRig Trellis 2 Windows'
    } catch {
        Invoke-WebRequest -Uri $Uri -OutFile $temporary -UseBasicParsing
    }
    Move-Item -LiteralPath $temporary -Destination $Destination -Force
}

if (-not $launcher) {
    Download-File 'https://github.com/IgorAherne/TRELLIS.2-stableprojectorz/releases/download/latest/trellis2-stableprojectorz_v22.zip' $Package
    Write-Output 'Extracting the Trellis 2 Windows runtime...'
    Remove-Item -LiteralPath $Runtime -Recurse -Force -ErrorAction SilentlyContinue
    Expand-Archive -LiteralPath $Package -DestinationPath $Runtime -Force
    $launcher = Get-ChildItem -LiteralPath $Runtime -Filter 'run-gradio.bat' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $launcher) { throw 'The Trellis 2 package was extracted, but run-gradio.bat was not found.' }

# The vendor's outer launcher does not forward command-line arguments, which
# otherwise forces app.py to remain on 127.0.0.1 regardless of OmniRig's host.
$launcherSource = Get-Content -LiteralPath $launcher.FullName -Raw
$forwardingSource = $launcherSource -replace '(?m)^call gradio-internal\.bat\s*$', 'call gradio-internal.bat %*'
if ($forwardingSource -ne $launcherSource) {
    Set-Content -LiteralPath $launcher.FullName -Value $forwardingSource -Encoding ASCII
    Write-Output 'Enabled Trellis 2 network arguments in its web launcher.'
}

# The upstream Windows bundle currently selects opencv-python-headless 5.x, which
# cannot read the bundled OpenEXR environment map. Pin the working Windows build
# before first-launch dependency installation.
$installPy = Get-ChildItem -LiteralPath $Runtime -Filter 'install.py' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if ($installPy) {
    $installSource = Get-Content -LiteralPath $installPy.FullName -Raw
    $patchedSource = $installSource.Replace('"opencv-python-headless"', '"opencv-contrib-python==4.12.0.88"')
    if ($patchedSource -ne $installSource) {
        Set-Content -LiteralPath $installPy.FullName -Value $patchedSource -Encoding UTF8
        Write-Output 'Pinned the OpenEXR-compatible OpenCV runtime.'
    }
}

# Keep the working interface on one normal desktop screen. The upstream page
# reserves a tall third column for sample images and uses a 724px preview even
# before accounting for the title and controls.
$appPy = Get-ChildItem -LiteralPath $Runtime -Filter 'app.py' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if ($appPy) {
    $appSource = Get-Content -LiteralPath $appPy.FullName -Raw
    $compactSource = $appSource.Replace('height: 722px;', 'height: min(560px, 67vh);')
    $compactSource = $compactSource.Replace('min-height: 400px;', 'min-height: 280px;')
    $compactSource = $compactSource.Replace('height=400)', 'height=260)')
    $compactSource = $compactSource.Replace('height=724,', 'height=560,')
    $compactSource = $compactSource -replace '(?m)^\s*# 3\. Examples Panel \(Needs the image_prompt from inputs\)\r?\n\s*create_examples_panel\(inputs\["image_prompt"\]\)\r?\n', ''
    $compactSource = $compactSource.Replace('    ## Image to 3D Asset with [TRELLIS.2](https://microsoft.github.io/TRELLIS.2)', '    ## TRELLIS.2 — Image to 3D')
    $compactSource = $compactSource.Replace('Extract GLB', 'Export GLB for Rigify')
    $compactSource = $compactSource.Replace('* Upload an image (preferably with an alpha-masked foreground object) and click Generate to create a 3D asset.', '* For Rigify: use an upright, full-body A-pose or T-pose on a clean or transparent background. Keep the arms, legs, and hands visibly separated.')
    $compactSource = $compactSource.Replace('* Click Export GLB for Rigify to export and download the generated GLB file if you''re satisfied with the result. Otherwise, try another time.', '* Generate the character, then choose **Export GLB for Rigify**. Open that downloaded `.glb` in the **Rigify** AI Rig.')
    if (-not $compactSource.Contains('HB_AUTOSAVE')) {
        $autosavePatch = @'
    # HyperBridge durable autosave: preserve the expensive result even when
    # Gradio loses its browser event stream after generation.
    autosave_path = ""
    try:
        progress(0.95, desc="Saving recoverable GLB...")
        autosave_dir = os.path.join(os.path.expanduser("~"), "Downloads", "Trellis 2 Autosaves")
        os.makedirs(autosave_dir, exist_ok=True)
        autosave_stamp = datetime.now().strftime("%Y-%m-%dT%H%M%S.%f")[:-3]
        autosave_path = os.path.join(autosave_dir, f"Trellis 2 {autosave_stamp}.glb")
        autosave_working = autosave_path[:-4] + ".working.glb"
        worker.extract_glb(state, int(decimation_target), int(texture_size), autosave_working)
        os.replace(autosave_working, autosave_path)
        print(f"[HB_AUTOSAVE] {autosave_path}", flush=True)
    except Exception as autosave_error:
        print(f"[HB_AUTOSAVE_ERROR] {type(autosave_error).__name__}: {autosave_error}", flush=True)

'@
        $compactSource = $compactSource.Replace('    # --- HTML Construction ---', $autosavePatch + '    # --- HTML Construction ---')
        $compactSource = $compactSource.Replace('    <div class="previewer-container">', '    <div class="previewer-container">' + "`n" + '        <div style="margin-bottom:10px;padding:10px 12px;border:1px solid #3d7180;border-radius:10px;background:#0b1b27;color:#d9f8ff">Recoverable GLB: {autosave_path or ''automatic save was unavailable; use Export GLB for Rigify''}</div>')
    }
    # Keep this outside the autosave marker guard so older, partially patched
    # installations are upgraded as well. These replacements are idempotent.
    $compactSource = $compactSource.Replace("    resolution: str,`n    ss_guidance_strength", "    resolution: str,`n    decimation_target: int,`n    texture_size: int,`n    ss_guidance_strength")
    $compactSource = $compactSource.Replace('            inputs["image_prompt"], inputs["seed"], inputs["resolution"],', '            inputs["image_prompt"], inputs["seed"], inputs["resolution"], inputs["decimation_target"], inputs["texture_size"],')
    if (-not $compactSource.Contains('hb-trellis-running')) {
        $watchdogPatch = @'
    function hbShowRecovery(){if(document.getElementById('hb-trellis-recovery'))return;const box=document.createElement('div');box.id='hb-trellis-recovery';box.style.cssText='position:fixed;z-index:99999;left:18px;right:18px;bottom:18px;padding:16px;border:1px solid #55d7e8;border-radius:14px;background:#071522;color:#eefcff;box-shadow:0 12px 40px #0009;font:15px system-ui';box.innerHTML='<b>Trellis finished or the browser connection ended.</b><br>The completed GLB is automatically saved in Downloads &rsaquo; Trellis 2 Autosaves.<br><button style="margin-top:10px;padding:9px 14px;border:0;border-radius:9px;background:#69e4c1;font-weight:700" onclick="localStorage.removeItem('hb-trellis-running');location.reload()">Reload Trellis</button>';document.body.appendChild(box)}
    async function hbCheckQueue(){const started=Number(localStorage.getItem('hb-trellis-running')||0);if(!started||Date.now()-started<15000)return;try{const response=await fetch('/gradio_api/queue/status?now='+Date.now(),{cache:'no-store'});const status=await response.json();if(status.queue_size===0)hbShowRecovery()}catch(_){}}
    document.addEventListener('click',event=>{const button=event.target.closest('button');if(button&&/generate/i.test(button.innerText||'')){localStorage.setItem('hb-trellis-running',String(Date.now()));document.getElementById('hb-trellis-recovery')?.remove()}},true);
    addEventListener('pageshow',hbCheckQueue);addEventListener('focus',hbCheckQueue);addEventListener('online',hbCheckQueue);document.addEventListener('visibilitychange',()=>{if(!document.hidden)hbCheckQueue()});setInterval(hbCheckQueue,5000);

'@
        $compactSource = $compactSource.Replace('    function refreshView(mode, step) {', $watchdogPatch + '    function refreshView(mode, step) {')
    }
    if ($compactSource -ne $appSource) {
        Set-Content -LiteralPath $appPy.FullName -Value $compactSource -Encoding UTF8
        Write-Output 'Compacted the Trellis 2 web page and added its Rigify-ready GLB guidance.'
    }
}

$link = (New-Object -ComObject WScript.Shell).CreateShortcut($DesktopShortcut)
$link.TargetPath = 'powershell.exe'
$link.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $WebLauncher + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = '%SystemRoot%\System32\imageres.dll,174'
$link.Save()
Remove-Item (Join-Path $Desktop 'Trellis 2 Windows.lnk') -Force -ErrorAction SilentlyContinue

$webPage = Join-Path $Desktop 'Trellis 2 Windows.html'
@"
<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="refresh" content="0;url=http://${lanIp}:8080/">
<title>Trellis 2 Windows</title></head><body>
<p>Opening <a href="http://${lanIp}:8080/">Trellis 2 Windows</a>…</p>
<script>location.replace('http://${lanIp}:8080/');</script>
</body></html>
"@ | Set-Content -LiteralPath $webPage -Encoding UTF8
Remove-Item (Join-Path $Desktop 'Trellis 2 Windows.url') -Force -ErrorAction SilentlyContinue

if (-not (Get-NetFirewallRule -DisplayName 'HyperBridge Trellis 2 Windows' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName 'HyperBridge Trellis 2 Windows' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8080 -RemoteAddress LocalSubnet | Out-Null
}

$metadata = [ordered]@{
    source = 'IgorAherne/TRELLIS.2-stableprojectorz'
    upstream = 'microsoft/TRELLIS.2'
    installed = (Get-Date).ToString('o')
    minimum_vram_mb = 8192
    launcher = $launcher.FullName
}
$metadata | ConvertTo-Json | Set-Content -LiteralPath $MetadataPath -Encoding UTF8

if ($AlreadyInstalled) {
    Write-Output 'HB_ALREADY_INSTALLED=Trellis 2 Windows was already installed. Its desktop HTML web page and Rig Setup launcher were checked and refreshed.'
} else {
    Write-Output 'Trellis 2 Windows is ready. Its HTML web page is on the desktop and its service launcher is in the Rig Setup folder.'
}
