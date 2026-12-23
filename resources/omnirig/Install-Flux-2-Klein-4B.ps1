$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Flux-2-Klein-4B'
$Venv = Join-Path $Root 'venv'
$Python = Join-Path $Venv 'Scripts\python.exe'
$Server = Join-Path $Root 'flux2-klein-server.py'
$Starter = Join-Path $Root 'Start-Flux-2-Klein-4B.ps1'
$Marker = Join-Path $Root 'installed.ok'
$Desktop = [Environment]::GetFolderPath('Desktop')
$RigSetup = Join-Path $Desktop 'Rig Setup'
Write-Output 'OmniRig - Flux 2 Klein (4B) installer'

$gpu = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'NVIDIA' } | Select-Object -First 1
if (-not $gpu -or -not (Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue)) { throw 'An NVIDIA CUDA GPU and current NVIDIA driver are required.' }
$memory = & nvidia-smi.exe --query-gpu=memory.total --format=csv,noheader,nounits 2>$null | Select-Object -First 1
if ([int]($memory -replace '\D','') -lt 13000) { throw 'Flux 2 Klein (4B) requires at least 13 GB of NVIDIA VRAM.' }
$freeGb = [math]::Floor((Get-PSDrive C).Free / 1GB)
if ($freeGb -lt 45 -and -not (Test-Path $Marker)) { throw "Flux 2 Klein (4B) requires 45 GB free on C:, but only $freeGb GB is available. Nothing was downloaded." }
New-Item -ItemType Directory -Force $Root,$RigSetup | Out-Null

if (-not (Get-Command py.exe -ErrorAction SilentlyContinue) -and -not (Test-Path (Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\python.exe'))) {
    if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) { throw 'Python 3.12 is missing and winget is unavailable.' }
    winget install --id Python.Python.3.12 --exact --silent --accept-source-agreements --accept-package-agreements
    if ($LASTEXITCODE -ne 0) { throw 'Python 3.12 could not be installed with winget.' }
}
if (-not (Test-Path $Python)) {
    $systemPython = Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\python.exe'
    if (Test-Path $systemPython) { & $systemPython -m venv $Venv } else { & py.exe -3.12 -m venv $Venv }
    if ($LASTEXITCODE -ne 0) { throw 'Python could not create the Flux virtual environment.' }
}
& $Python -m pip install --upgrade pip wheel
if ($LASTEXITCODE -ne 0) { throw 'Could not update pip.' }
& $Python -m pip install torch torchvision --index-url https://download.pytorch.org/whl/cu128
if ($LASTEXITCODE -ne 0) { throw 'CUDA PyTorch installation failed.' }
& $Python -m pip install 'git+https://github.com/huggingface/diffusers.git' transformers accelerate safetensors huggingface_hub pillow
if ($LASTEXITCODE -ne 0) { throw 'Flux 2 Klein dependencies could not be installed.' }
& $Python -c "import torch; from diffusers import Flux2KleinPipeline; assert torch.cuda.is_available(); print(torch.cuda.get_device_name(0))"
if ($LASTEXITCODE -ne 0) { throw 'Flux dependency or CUDA validation failed.' }
if (-not (Test-Path $Marker)) {
    Write-Output 'Downloading the official Flux 2 Klein (4B) model...'
    $env:HF_HOME = Join-Path $Root 'models'
    & $Python -c "from huggingface_hub import snapshot_download; snapshot_download('black-forest-labs/FLUX.2-klein-4B')"
    if ($LASTEXITCODE -ne 0) { throw 'The official Flux 2 Klein (4B) model could not be downloaded.' }
    Set-Content -LiteralPath $Marker -Value 'black-forest-labs/FLUX.2-klein-4B' -Encoding ASCII
}

$lanIp = Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } | Sort-Object InterfaceMetric | ForEach-Object { $_.IPv4Address.IPAddress } | Select-Object -First 1
if (-not $lanIp) { $lanIp = '127.0.0.1' }
if (-not (Get-NetFirewallRule -DisplayName 'HyperBridge Flux 2 Klein (4B)' -ErrorAction SilentlyContinue)) { New-NetFirewallRule -DisplayName 'HyperBridge Flux 2 Klein (4B)' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8090 -RemoteAddress LocalSubnet | Out-Null }
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $RigSetup 'Flux 2 Klein (4B).lnk'))
$shortcut.TargetPath = 'powershell.exe'; $shortcut.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $Starter + '"'; $shortcut.WorkingDirectory = $Root; $shortcut.IconLocation = '%SystemRoot%\System32\imageres.dll,174'; $shortcut.Save()
$taskAction = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument ('-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "' + $Starter + '" -NoBrowser')
$taskTrigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$taskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Seconds 0) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName 'HyperBridge Flux 2 Klein (4B)' -Action $taskAction -Trigger $taskTrigger -Settings $taskSettings -Force | Out-Null
Start-ScheduledTask -TaskName 'HyperBridge Flux 2 Klein (4B)'
$html = @"
<!doctype html><meta charset="utf-8"><title>Flux 2 Klein (4B)</title><meta http-equiv="refresh" content="0;url=http://${lanIp}:8090/"><p>Opening <a href="http://${lanIp}:8090/">Flux 2 Klein (4B)</a>...</p>
"@
Set-Content -LiteralPath (Join-Path $Desktop 'Flux 2 Klein (4B).html') -Value $html -Encoding UTF8
Write-Output 'Flux 2 Klein (4B) is installed. Open its HTML page or Rig Setup shortcut from the desktop.'
