$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Q4KM-27B-Windows'
$Runtime = Join-Path $Root 'runtime'
$Models = Join-Path $Root 'models'
$Model = Join-Path $Models 'Qwen3.8-27B-Q4_K_M.gguf'
$Projector = Join-Path $Models 'mmproj-Qwen3.8-27B-f16.gguf'
$Launcher = Join-Path $Root 'Start-Qwen-Q4KM-27B-Windows.ps1'
$ErrorFile = Join-Path $Root 'install-error.txt'
$Port = 8787
$TaskName = 'HyperBridge Qwen Q4_K_M 27B Windows'

New-Item -ItemType Directory -Force -Path $Root,$Runtime,$Models | Out-Null
Remove-Item -LiteralPath $ErrorFile -Force -ErrorAction SilentlyContinue
trap {
    $detail = ($_ | Out-String).Trim()
    if ([string]::IsNullOrWhiteSpace($detail)) { $detail = 'The installer stopped without returning an error message.' }
    Set-Content -LiteralPath $ErrorFile -Value $detail -Encoding UTF8
    Write-Output "OmniRig installer error: $detail"
    exit 1
}

Write-Output 'OmniRig - Qwen Q4_K_M (27B) Windows installer'
if (-not (Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue)) {
    throw 'An NVIDIA CUDA GPU was not detected. Install the NVIDIA driver before installing this rig.'
}
$totalRam = [int64](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
if ($totalRam -lt 30GB) { throw 'Qwen Q4_K_M (27B) Windows requires at least 32 GB of system RAM.' }
if ((Get-PSDrive -Name C).Free -lt 40GB) { throw 'Qwen Q4_K_M (27B) Windows requires at least 40 GB free on drive C:.' }
if (-not (Test-Path -LiteralPath $Launcher)) { throw 'The Qwen 27B launcher was not transferred by OmniRig.' }

function Download-File([string]$Uri, [string]$Destination, [int64]$MinimumBytes) {
    if ((Test-Path -LiteralPath $Destination) -and (Get-Item -LiteralPath $Destination).Length -ge $MinimumBytes) {
        Write-Output "Preserving $([IO.Path]::GetFileName($Destination))"
        return
    }
    $temporary = "$Destination.download"
    Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
    Write-Output "Downloading $([IO.Path]::GetFileName($Destination))"
    try {
        Start-BitsTransfer -Source $Uri -Destination $temporary -DisplayName 'OmniRig Qwen 27B'
    } catch {
        Invoke-WebRequest -Uri $Uri -OutFile $temporary -UseBasicParsing
    }
    if (-not (Test-Path -LiteralPath $temporary) -or (Get-Item -LiteralPath $temporary).Length -lt $MinimumBytes) {
        throw "$([IO.Path]::GetFileName($Destination)) did not download completely. The partial file was preserved for diagnosis."
    }
    Move-Item -LiteralPath $temporary -Destination $Destination -Force
}

Write-Output 'Downloading the latest llama.cpp CUDA 12 runtime...'
$release = Invoke-RestMethod -Uri 'https://api.github.com/repos/ggml-org/llama.cpp/releases/latest' -Headers @{ 'User-Agent' = 'HyperBridge' }
$cudaAsset = $release.assets | Where-Object { $_.name -match '^llama-.*bin-win-cuda-12.*-x64\.zip$' } | Select-Object -First 1
$cudartAsset = $release.assets | Where-Object { $_.name -match '^cudart-llama-bin-win-cuda-12.*-x64\.zip$' } | Select-Object -First 1
if (-not $cudaAsset) {
    # Stable releases can contain only a nightly-tag pointer. Resolve that build
    # rather than assuming the latest release contains the binary archives.
    $nightlyPointer = $release.assets | Where-Object { $_.name -eq 'nightly-tag.txt' } | Select-Object -First 1
    if (-not $nightlyPointer) { throw 'llama.cpp did not publish a Windows CUDA runtime or a nightly build pointer.' }
    $pointerFile = Join-Path $Root 'nightly-tag.txt'
    Invoke-WebRequest -Uri $nightlyPointer.browser_download_url -OutFile $pointerFile -UseBasicParsing
    $nightlyTag = (Get-Content -LiteralPath $pointerFile -Raw).Trim()
    if ([string]::IsNullOrWhiteSpace($nightlyTag)) { throw 'The llama.cpp nightly build pointer was empty.' }
    Write-Output "Resolving llama.cpp nightly build $nightlyTag..."
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/$nightlyTag" -Headers @{ 'User-Agent' = 'HyperBridge' }
    $cudaAsset = $release.assets | Where-Object { $_.name -match '^llama-.*bin-win-cuda-12.*-x64\.zip$' } | Select-Object -First 1
    $cudartAsset = $release.assets | Where-Object { $_.name -match '^cudart-llama-bin-win-cuda-12.*-x64\.zip$' } | Select-Object -First 1
}
if (-not $cudaAsset) { throw 'No Windows x64 CUDA 12 llama.cpp runtime was available in the current stable or nightly release.' }
$cudaZip = Join-Path $Root $cudaAsset.name
Download-File $cudaAsset.browser_download_url $cudaZip 10MB
Expand-Archive -LiteralPath $cudaZip -DestinationPath $Runtime -Force
if ($cudartAsset) {
    $cudartZip = Join-Path $Root $cudartAsset.name
    Download-File $cudartAsset.browser_download_url $cudartZip 1MB
    Expand-Archive -LiteralPath $cudartZip -DestinationPath $Runtime -Force
}
$Server = Get-ChildItem $Runtime -Filter 'llama-server.exe' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
if (-not $Server) { throw 'The llama.cpp CUDA archive was extracted, but llama-server.exe was not found.' }

Write-Output 'Downloading Qwen3.8-27B Q4_K_M (17.77 GB)...'
Download-File 'https://huggingface.co/bartowski/Qwen3.8-27B-GGUF/resolve/main/Qwen3.8-27B-Q4_K_M.gguf?download=true' $Model 16GB
Write-Output 'Downloading the Qwen3.8 vision projector for image attachments...'
Download-File 'https://huggingface.co/bartowski/Qwen3.8-27B-GGUF/resolve/main/mmproj-Qwen3.8-27B-f16.gguf?download=true' $Projector 500MB

$arguments = @(
    '--model', ('"' + $Model + '"'),
    '--mmproj', ('"' + $Projector + '"'),
    '--host', '127.0.0.1', '--port', [string]$Port,
    '--ctx-size', '8192', '--parallel', '1',
    '--n-gpu-layers', 'auto', '--fit', 'on', '--fit-target', '1536', '--fit-ctx', '4096',
    '--flash-attn', 'auto', '--cache-type-k', 'q8_0', '--cache-type-v', 'q8_0',
    '--jinja', '--spec-type', 'draft-mtp'
) -join ' '
$TaskAction = New-ScheduledTaskAction -Execute $Server -Argument $arguments -WorkingDirectory $Root
$TaskTrigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$TaskPrincipal = New-ScheduledTaskPrincipal -UserId ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
$TaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
Register-ScheduledTask -TaskName $TaskName -Action $TaskAction -Trigger $TaskTrigger -Principal $TaskPrincipal -Settings $TaskSettings -Description 'Runs Qwen3.8-27B Q4_K_M with automatic CUDA memory fitting.' -Force | Out-Null

$desktop = [Environment]::GetFolderPath('Desktop')
$rigSetup = Join-Path $desktop 'Rig Setup'
New-Item -ItemType Directory -Force -Path $rigSetup | Out-Null
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $rigSetup 'Qwen Q4_K_M (27B) Windows.lnk'))
$link.TargetPath = 'powershell.exe'
$link.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $Launcher + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = '%SystemRoot%\System32\imageres.dll,67'
$link.Save()
@'
<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="refresh" content="0;url=http://127.0.0.1:8787/"><title>Qwen Q4_K_M (27B) Windows</title></head><body><p>Opening <a href="http://127.0.0.1:8787/">Qwen Q4_K_M (27B) Windows</a>...</p><script>location.replace('http://127.0.0.1:8787/');</script></body></html>
'@ | Set-Content -LiteralPath (Join-Path $desktop 'Qwen Q4_K_M (27B) Windows.html') -Encoding UTF8

Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'llama-server.exe' -and $_.CommandLine -Like '*Qwen3.8-27B-Q4_K_M.gguf*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-ScheduledTask -TaskName $TaskName
Write-Output 'Qwen Q4_K_M (27B) Windows is installed. The first launch can take several minutes while llama.cpp maps and fits the model.'
