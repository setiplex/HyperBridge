$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Image-2.1'
$Venv = Join-Path $Root '.venv'
$App = Join-Path $Root 'qwen-image-2.1.py'
$Cache = Join-Path $Root 'models'

Write-Output 'OmniRig · Qwen-Image 2.1 direct installer'
New-Item -ItemType Directory -Force -Path $Root, $Cache | Out-Null

$gpu = Get-CimInstance Win32_VideoController | Where-Object Name -Match 'NVIDIA' | Select-Object -First 1
if (-not $gpu) { throw 'An NVIDIA CUDA GPU was not detected. Qwen-Image 2.1 direct mode requires an NVIDIA GPU.' }
$ramGiB = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
if ($ramGiB -lt 32) { Write-Output "Warning: Only $ramGiB GiB system RAM was detected. 64 GiB is recommended." }
$driveLetter = ([IO.Path]::GetPathRoot($Root)).Substring(0, 1)
$drive = Get-PSDrive -Name $driveLetter
if ($drive.Free -lt 50GB) { throw 'At least 50 GB of free disk space is required for the runtime and model cache.' }

function Ensure-WingetPackage([string]$Id) {
    & $script:Winget install --id $Id --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
    if ($LASTEXITCODE -ne 0) { throw "Could not install $Id with winget." }
}

function Install-GitFallback {
    Write-Output 'Winget could not install Git. Downloading the official Git for Windows installer...'
    $release = Invoke-RestMethod 'https://api.github.com/repos/git-for-windows/git/releases/latest' -Headers @{ 'User-Agent'='HyperBridge-OmniRig' }
    $asset = $release.assets | Where-Object { $_.name -match '^Git-[\d.]+-64-bit\.exe$' } | Select-Object -First 1
    if (-not $asset) { throw 'The official Git for Windows release did not contain a 64-bit installer.' }
    $installer = Join-Path $env:TEMP 'hyperbridge-git-installer.exe'
    try {
        Invoke-WebRequest $asset.browser_download_url -OutFile $installer -UseBasicParsing
        $process = Start-Process $installer -ArgumentList '/VERYSILENT','/NORESTART','/SP-' -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "The Git for Windows installer returned exit code $($process.ExitCode)." }
    } finally { Remove-Item $installer -Force -ErrorAction SilentlyContinue }
}

function Install-PythonFallback {
    Write-Output 'Winget could not install Python. Downloading the official Python 3.12 installer...'
    $installer = Join-Path $env:TEMP 'hyperbridge-python-3.12.10-amd64.exe'
    try {
        Invoke-WebRequest 'https://www.python.org/ftp/python/3.12.10/python-3.12.10-amd64.exe' -OutFile $installer -UseBasicParsing
        $process = Start-Process $installer -ArgumentList '/quiet','InstallAllUsers=0','PrependPath=1','Include_test=0','Include_launcher=0','Include_doc=0' -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "The Python installer returned exit code $($process.ExitCode)." }
    } finally { Remove-Item $installer -Force -ErrorAction SilentlyContinue }
}

$Winget = Get-Command winget.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1
if (-not $Winget) {
    $Winget = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WindowsApps\winget.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName -First 1
}
if (-not $Winget) { throw 'Windows Package Manager (winget) is unavailable. Run PC Bridge Enable SSH again so it can finish installing winget.' }
$git = Get-Command git.exe -ErrorAction SilentlyContinue
if (-not $git) {
    $gitExecutable = @('C:\Program Files\Git\cmd\git.exe', "$env:LOCALAPPDATA\Programs\Git\cmd\git.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($gitExecutable) { $env:Path = "$(Split-Path $gitExecutable);$env:Path"; $git = Get-Command git.exe -ErrorAction SilentlyContinue }
}
if (-not $git) {
    try { Ensure-WingetPackage 'Git.Git' } catch { Install-GitFallback }
    $gitPath = 'C:\Program Files\Git\cmd'
    if (Test-Path (Join-Path $gitPath 'git.exe')) { $env:Path = "$gitPath;$env:Path" }
}
if (-not (Get-Command git.exe -ErrorAction SilentlyContinue)) { throw 'Git installation completed, but git.exe could not be located.' }

$vcRuntime = Join-Path $env:TEMP 'hyperbridge-vc-redist-x64.exe'
try {
    Invoke-WebRequest 'https://aka.ms/vs/17/release/vc_redist.x64.exe' -OutFile $vcRuntime -UseBasicParsing
    $vcProcess = Start-Process $vcRuntime -ArgumentList '/install','/quiet','/norestart' -Wait -PassThru
    if ($vcProcess.ExitCode -notin @(0, 1638, 3010)) { throw "Microsoft Visual C++ Runtime installation returned exit code $($vcProcess.ExitCode)." }
} finally { Remove-Item $vcRuntime -Force -ErrorAction SilentlyContinue }

$python = Get-Command python.exe -ErrorAction SilentlyContinue
if ($python -and $python.Source -like '*\Microsoft\WindowsApps\python.exe') { $python = $null }
if (-not $python) {
    $python = Get-ChildItem "$env:LOCALAPPDATA\Programs\Python\Python312\python.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $python) {
    try { Ensure-WingetPackage 'Python.Python.3.12' } catch { Install-PythonFallback }
    $python = Get-ChildItem "$env:LOCALAPPDATA\Programs\Python\Python312\python.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $python) { throw 'Python 3.12 could not be located after installation.' }
$pythonPath = if ($python.Source) { $python.Source } else { $python.FullName }

if (-not (Test-Path (Join-Path $Venv 'Scripts\python.exe'))) {
    & $pythonPath -m venv $Venv
    if ($LASTEXITCODE -ne 0) { throw 'Python could not create the Qwen-Image virtual environment.' }
}
$py = Join-Path $Venv 'Scripts\python.exe'
& $py -m pip install --upgrade pip 'setuptools<82' wheel
if ($LASTEXITCODE -ne 0) { throw 'Could not update pip, setuptools, and wheel.' }
& $py -m pip install torch torchvision --index-url https://download.pytorch.org/whl/cu128
if ($LASTEXITCODE -ne 0) { throw 'CUDA PyTorch failed to install.' }
& $py -m pip install 'transformers>=5.17' accelerate pillow safetensors huggingface_hub
if ($LASTEXITCODE -ne 0) { throw 'The Qwen-Image Python libraries failed to install.' }
& $py -m pip install --upgrade 'git+https://github.com/huggingface/diffusers'
if ($LASTEXITCODE -ne 0) { throw 'The Qwen-Image version of Diffusers failed to install from GitHub.' }
& $py -c "import torch, transformers, diffusers, accelerate; assert torch.cuda.is_available(), 'CUDA is unavailable to PyTorch after installation'; print(torch.cuda.get_device_name(0))"
if ($LASTEXITCODE -ne 0) { throw 'The Qwen-Image environment installed, but its CUDA runtime validation failed.' }

$desktop = [Environment]::GetFolderPath('Desktop')
$rigSetup = Join-Path $desktop 'Rig Setup'
New-Item -ItemType Directory -Force -Path $rigSetup | Out-Null
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $rigSetup 'Windows Rig 2.lnk'))
$link.TargetPath = 'powershell.exe'
$link.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $Root 'Start-Windows-Rig-2.ps1') + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = "$env:SystemRoot\System32\imageres.dll,67"
$link.Save()
Remove-Item (Join-Path $desktop 'Qwen Image 2.1.lnk') -Force -ErrorAction SilentlyContinue

Write-Output 'Windows Rig 2 is ready in the desktop Rig Setup folder. Its model downloads on first launch.'
