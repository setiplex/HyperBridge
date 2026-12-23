$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Rigify'
$Script = Join-Path $Root 'hyperbridge-rigify.py'
$Launcher = Join-Path $Root 'Start-Rigify-Windows.ps1'
$TokenRigInstaller = Join-Path $Root 'Install-TokenRig-Windows.ps1'
$TokenRigRunner = Join-Path $Root 'Run-TokenRig-Windows.ps1'
$TokenRigMotion = Join-Path $Root 'tokenrig-motion-pack.py'
$Desktop = [Environment]::GetFolderPath('Desktop')
$RigSetup = Join-Path $Desktop 'Rig Setup'
New-Item -ItemType Directory -Force -Path $Root,$RigSetup | Out-Null

Write-Output 'OmniRig - Rigify installer'
if ((Get-PSDrive -Name C).Free -lt 10GB) { throw 'Rigify requires at least 10 GB of free space on drive C:.' }
if (-not (Test-Path $Script) -or -not (Test-Path $Launcher) -or -not (Test-Path $TokenRigInstaller) -or -not (Test-Path $TokenRigRunner) -or -not (Test-Path $TokenRigMotion)) { throw 'The HyperBridge Rigify workflow files were not transferred.' }

$Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation" -Filter blender.exe -File -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $Blender) {
    if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) { throw 'Blender is not installed and winget is unavailable.' }
    Write-Output 'Installing Blender from Blender Foundation...'
    & winget.exe install --id BlenderFoundation.Blender --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
    if ($LASTEXITCODE -ne 0) { throw 'Blender could not be installed with winget.' }
    $Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation" -Filter blender.exe -File -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
}
if (-not $Blender) { throw 'Blender installation completed, but blender.exe was not found.' }

# The XCP console uses a basic virtual display adapter. Blender's OpenGL window
# can bind to that adapter even while the passed-through NVIDIA GPU is healthy.
# Prefer the NVIDIA GPU for Blender and record its Vulkan device so the launcher
# never falls back to the basic adapter.
$gpuPreferences = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
New-Item -Path $gpuPreferences -Force | Out-Null
New-ItemProperty -Path $gpuPreferences -Name $Blender.FullName -Value 'GpuPreference=2;' -PropertyType String -Force | Out-Null
$deviceListing = (& $Blender.FullName --background --gpu-backend vulkan --gpu-device help 2>&1 | Out-String)
$nvidiaDevice = [regex]::Match($deviceListing, '(?m)^\s*\d+\s+(\S+)\s+NVIDIA\s+').Groups[1].Value
if (-not $nvidiaDevice) { throw 'Blender could not find the passed-through NVIDIA GPU through Vulkan.' }
Set-Content -LiteralPath (Join-Path $Root 'gpu-device.txt') -Value $nvidiaDevice -Encoding ASCII

& $TokenRigInstaller

$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $RigSetup 'Rigify.lnk'))
$link.TargetPath = 'powershell.exe'
$link.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $Launcher + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = $Blender.FullName + ',0'
$link.Save()

$protocol = 'HKCU:\Software\Classes\hyperbridge-rigify'
New-Item -Path (Join-Path $protocol 'shell\open\command') -Force | Out-Null
Set-Item -Path $protocol -Value 'URL:HyperBridge Rigify Launcher'
New-ItemProperty -Path $protocol -Name 'URL Protocol' -Value '' -PropertyType String -Force | Out-Null
Set-Item -Path (Join-Path $protocol 'shell\open\command') -Value ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + $Launcher + '"')

$guide = Join-Path $Desktop 'Rigify.html'
@'
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Rigify - HyperBridge</title><style>
*{box-sizing:border-box}body{margin:0;background:#07111f;color:#edf8ff;font:16px Segoe UI,system-ui,sans-serif}.wrap{width:min(900px,calc(100% - 32px));margin:32px auto}.hero,.card{border:1px solid #294961;background:#0b1a2a;border-radius:20px;padding:24px;box-shadow:0 20px 60px #0006}.hero h1{margin:0 0 8px;font-size:34px}.hero p{color:#a9c5d7}.launch{display:inline-flex;margin:12px 0 4px;padding:14px 24px;border:0;border-radius:12px;background:#6ee7c0;color:#06131c;font-size:16px;font-weight:800;cursor:pointer}.launch:hover{background:#8ff0d1}.steps{display:grid;grid-template-columns:repeat(5,1fr);gap:12px;margin-top:18px}.card{padding:18px}.n{display:grid;place-items:center;width:34px;height:34px;border-radius:50%;background:#6ee7c0;color:#06131c;font-weight:900}.card h2{font-size:16px}.card p{font-size:13px;color:#acc5d4;line-height:1.5}.note{margin-top:18px;padding:16px;border-left:4px solid #62dce8;background:#10263a}@media(max-width:760px){.steps{grid-template-columns:1fr}}
</style></head><body><main class="wrap"><section class="hero"><h1>Rigify</h1><p>Turn a Trellis GLB into an animated character in Blender.</p><button class="launch" onclick="location.href='hyperbridge-rigify:open'">Open Rigify in Blender</button><div class="steps"><article class="card"><span class="n">1</span><h2>Open</h2><p>Click the button above to launch the NVIDIA-powered Blender workspace.</p></article><article class="card"><span class="n">2</span><h2>Choose</h2><p>Click Auto Rig Trellis GLB and select the GLB exported by Trellis.</p></article><article class="card"><span class="n">3</span><h2>Automatic setup</h2><p>Rigify centers, scales, simplifies, rigs, and binds the character.</p></article><article class="card"><span class="n">4</span><h2>Automatic export</h2><p>The completed rigged GLB is written to your Downloads folder.</p></article><article class="card"><span class="n">5</span><h2>Optional review</h2><p>Use the manual controls only if the generated character needs correction.</p></article></div><div class="note"><b>One action inside Blender:</b> Open the <b>Rigify</b> tab and click <b>Auto Rig Trellis GLB</b>. Choose the file; everything else runs automatically.</div></section></main></body></html>
'@ | Set-Content -LiteralPath $guide -Encoding UTF8

Write-Output "Rigify is ready on NVIDIA Vulkan device $nvidiaDevice. Open Desktop\Rig Setup\Rigify and follow the numbered Blender panel."
