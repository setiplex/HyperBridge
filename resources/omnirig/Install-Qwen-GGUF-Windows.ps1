$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-GGUF-Windows'
$Runtime = Join-Path $Root 'runtime'
$Models = Join-Path $Root 'models'
$App = Join-Path $Root 'qwen-gguf-windows.py'
$WebServer = Join-Path $Root 'qwen-gguf-addon-server.py'
$WebConfig = Join-Path $Root 'addon-config.json'
New-Item -ItemType Directory -Force -Path $Root,$Runtime,$Models | Out-Null

Write-Output 'OmniRig · Qwen GGUF Windows native installer'
if (-not (Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue)) {
    throw 'An NVIDIA CUDA GPU was not detected. Install the NVIDIA driver before running Qwen GGUF Windows.'
}
if ((Get-PSDrive -Name C).Free -lt 40GB) {
    throw 'Qwen GGUF Windows requires at least 40 GB of free space on drive C:.'
}

function Download-File([string]$Uri, [string]$Destination) {
    if ((Test-Path -LiteralPath $Destination) -and (Get-Item -LiteralPath $Destination).Length -gt 1MB) {
        Write-Output "Preserving $([IO.Path]::GetFileName($Destination))"
        return
    }
    Write-Output "Downloading $([IO.Path]::GetFileName($Destination))"
    $temporary = "$Destination.download"
    Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
    try {
        Start-BitsTransfer -Source $Uri -Destination $temporary -DisplayName 'OmniRig Qwen GGUF'
    } catch {
        Invoke-WebRequest -Uri $Uri -OutFile $temporary -UseBasicParsing
    }
    Move-Item -LiteralPath $temporary -Destination $Destination -Force
}

Write-Output 'Downloading the official stable-diffusion.cpp CUDA runtime...'
$release = Invoke-RestMethod -Uri 'https://api.github.com/repos/leejet/stable-diffusion.cpp/releases/latest' -Headers @{ 'User-Agent' = 'HyperBridge' }
$cudaAsset = $release.assets | Where-Object name -Like 'sd-*-bin-win-cuda12-x64.zip' | Select-Object -First 1
$cudartAsset = $release.assets | Where-Object name -EQ 'cudart-sd-bin-win-cu12-x64.zip' | Select-Object -First 1
if (-not $cudaAsset) { throw 'The stable-diffusion.cpp release does not contain a Windows CUDA build.' }
$cudaZip = Join-Path $Root 'stable-diffusion-cuda.zip'
Download-File $cudaAsset.browser_download_url $cudaZip
Expand-Archive -LiteralPath $cudaZip -DestinationPath $Runtime -Force
if ($cudartAsset) {
    $cudartZip = Join-Path $Root 'stable-diffusion-cudart.zip'
    Download-File $cudartAsset.browser_download_url $cudartZip
    Expand-Archive -LiteralPath $cudartZip -DestinationPath $Runtime -Force
}
if (-not (Get-ChildItem $Runtime -Filter 'sd-cli.exe' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1)) {
    throw 'The CUDA runtime downloaded, but sd-cli.exe was not found.'
}

Write-Output 'Downloading Qwen-Image 2.1 Q4_K_M denoiser...'
Download-File 'https://huggingface.co/unsloth/Qwen-Image-2.1-GGUF/resolve/main/qwen-image-2.1-Q4_K_M.gguf' (Join-Path $Models 'qwen-image-2.1-Q4_K_M.gguf')
Write-Output 'Downloading the matching Qwen-Image 2.1 VAE...'
Download-File 'https://huggingface.co/unsloth/Qwen-Image-2.1-FP8/resolve/main/vae/qwen_image_2.1_vae_bf16.safetensors' (Join-Path $Models 'qwen_image_2.1_vae_bf16.safetensors')
Write-Output 'Downloading the Qwen3-VL Q4_K_XL text encoder...'
Download-File 'https://huggingface.co/unsloth/Qwen3-VL-8B-Instruct-GGUF/resolve/main/Qwen3-VL-8B-Instruct-UD-Q4_K_XL.gguf' (Join-Path $Models 'Qwen3-VL-8B-Instruct-UD-Q4_K_XL.gguf')
Write-Output 'Downloading the Qwen3-VL vision projector for image attachments...'
Download-File 'https://huggingface.co/unsloth/Qwen3-VL-8B-Instruct-GGUF/resolve/main/mmproj-BF16.gguf' (Join-Path $Models 'mmproj-BF16.gguf')

$pythonw = $null
if (Get-Command py.exe -ErrorAction SilentlyContinue) {
    $pythonw = (& py.exe -3.12 -c 'import sys, pathlib; print(pathlib.Path(sys.executable).with_name("pythonw.exe"))' 2>$null | Select-Object -Last 1)
}
$knownPythonw = Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\pythonw.exe'
if ((-not $pythonw -or -not (Test-Path -LiteralPath $pythonw)) -and (Test-Path -LiteralPath $knownPythonw)) {
    $pythonw = $knownPythonw
}
if (-not $pythonw -or -not (Test-Path -LiteralPath $pythonw)) {
    if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) { throw 'Python 3.12 is required, and winget is unavailable.' }
    Write-Output 'Installing Python 3.12 for the native GGUF interface...'
    & winget.exe install --id Python.Python.3.12 --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
    if ($LASTEXITCODE -ne 0) { throw 'Python 3.12 could not be installed.' }
    $pythonw = (& "$env:LOCALAPPDATA\Programs\Python\Python312\python.exe" -c 'import sys, pathlib; print(pathlib.Path(sys.executable).with_name("pythonw.exe"))' | Select-Object -Last 1)
}
if (-not (Test-Path -LiteralPath $App)) { throw 'The Qwen GGUF native interface was not transferred.' }
if (-not (Test-Path -LiteralPath $WebServer)) { throw 'The Qwen GGUF web interface was not transferred.' }
if (-not (Test-Path -LiteralPath $WebConfig)) {
    @{ token = ([guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')) } | ConvertTo-Json | Set-Content -LiteralPath $WebConfig -Encoding UTF8
}
$webToken = (Get-Content -LiteralPath $WebConfig -Raw | ConvertFrom-Json).token

$desktop = [Environment]::GetFolderPath('Desktop')
$lanIp = Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } | Sort-Object InterfaceMetric | ForEach-Object { $_.IPv4Address.IPAddress } | Select-Object -First 1
if (-not $lanIp) { throw 'The VM LAN IPv4 address could not be determined.' }
$rigSetup = Join-Path $desktop 'Rig Setup'
New-Item -ItemType Directory -Force -Path $rigSetup | Out-Null
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $rigSetup 'Qwen GGUF Windows.lnk'))
$link.TargetPath = 'powershell.exe'
$link.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $Root 'Start-Qwen-GGUF-Windows.ps1') + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = '%SystemRoot%\System32\imageres.dll,67'
$link.Save()
Remove-Item (Join-Path $desktop 'Qwen GGUF Windows.lnk') -Force -ErrorAction SilentlyContinue

$webPage = Join-Path $desktop 'Qwen GGUF Windows.html'
@"
<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="refresh" content="0;url=http://${lanIp}:8765/?key=${webToken}">
<title>Qwen GGUF Windows</title></head><body>
<p>Opening <a href="http://${lanIp}:8765/?key=${webToken}">Qwen GGUF Windows</a>…</p>
<script>location.replace('http://${lanIp}:8765/?key=${webToken}');</script>
</body></html>
"@ | Set-Content -LiteralPath $webPage -Encoding UTF8
Remove-Item (Join-Path $desktop 'Qwen GGUF Windows.url') -Force -ErrorAction SilentlyContinue

if (-not (Get-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8765 -RemoteAddress LocalSubnet | Out-Null
} else {
    Set-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' -RemoteAddress LocalSubnet | Out-Null
    Get-NetFirewallRule -DisplayName 'HyperBridge Qwen GGUF Windows' | Get-NetFirewallPortFilter | Set-NetFirewallPortFilter -LocalPort 8765 | Out-Null
}

$Pythonw = Join-Path (Split-Path $pythonw) 'pythonw.exe'
$TaskName = 'HyperBridge Qwen GGUF Addon'
$TaskAction = New-ScheduledTaskAction -Execute $Pythonw -Argument ('"' + $WebServer + '"') -WorkingDirectory $Root
$TaskTrigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$TaskPrincipal = New-ScheduledTaskPrincipal -UserId ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
$TaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
Register-ScheduledTask -TaskName $TaskName -Action $TaskAction -Trigger $TaskTrigger -Principal $TaskPrincipal -Settings $TaskSettings -Force | Out-Null
Get-CimInstance Win32_Process | Where-Object { $_.Name -in 'python.exe','pythonw.exe' -and $_.CommandLine -Like '*qwen-gguf-addon-server.py*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-ScheduledTask -TaskName $TaskName

Write-Output 'Qwen GGUF Windows is ready. Its HTML web page is on the desktop and its service launcher is in the Rig Setup folder.'
