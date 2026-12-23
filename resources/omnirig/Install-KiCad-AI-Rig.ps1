$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\KiCad-AI-Rig'
$ErrorFile = Join-Path $Root 'install-error.txt'
$Marker = Join-Path $Root 'installed.json'
$Desktop = [Environment]::GetFolderPath('Desktop')
$RigSetup = Join-Path $Desktop 'Rig Setup'
$Projects = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'KiCad AI Projects'
$Server = Join-Path $Root 'kicad-ai-server.py'
$Launcher = Join-Path $Root 'Start-KiCad-AI-Rig.ps1'
$RigFeatureVersion = '2026.10.10.2'

Write-Output 'OmniRig - KiCad AI Rig (8B) installer'
New-Item -ItemType Directory -Force $Root,$RigSetup,$Projects | Out-Null
Remove-Item -LiteralPath $ErrorFile -Force -ErrorAction SilentlyContinue
trap {
    $detail = ($_ | Out-String).Trim()
    if ([string]::IsNullOrWhiteSpace($detail)) { $detail = 'The installer stopped without returning an error message.' }
    Set-Content -LiteralPath $ErrorFile -Value $detail -Encoding UTF8
    Write-Output "OmniRig installer error: $detail"
    exit 1
}
if (-not (Test-Path $Server) -or -not (Test-Path $Launcher)) { throw 'The KiCad AI Rig (8B) files were not transferred.' }
$freeGb = [math]::Floor((Get-PSDrive C).Free / 1GB)
if ($freeGb -lt 20 -and -not (Test-Path $Marker)) { throw "KiCad AI Rig (8B) requires 20 GB free on C:, but only $freeGb GB is available. Nothing was installed." }

function Find-CommandPath([string[]]$Names) {
    foreach ($name in $Names) { $command = Get-Command $name -ErrorAction SilentlyContinue; if ($command) { return $command.Source } }
    return $null
}
function Find-KiCadPath {
    $machinePath = [Environment]::GetEnvironmentVariable('Path','Machine')
    $userPath = [Environment]::GetEnvironmentVariable('Path','User')
    $env:Path = "$machinePath;$userPath"
    $command = Find-CommandPath @('kicad.exe')
    if ($command -and (Test-Path $command)) { return $command }

    $candidates = @(
        "$env:ProgramFiles\KiCad\10.0\bin\kicad.exe",
        "$env:ProgramFiles\KiCad\9.0\bin\kicad.exe",
        "$env:ProgramFiles\KiCad\8.0\bin\kicad.exe",
        "${env:ProgramFiles(x86)}\KiCad\10.0\bin\kicad.exe",
        "${env:ProgramFiles(x86)}\KiCad\9.0\bin\kicad.exe",
        "$env:LOCALAPPDATA\Programs\KiCad\10.0\bin\kicad.exe",
        "$env:LOCALAPPDATA\Programs\KiCad\9.0\bin\kicad.exe"
    )
    foreach ($candidate in $candidates) { if ($candidate -and (Test-Path -LiteralPath $candidate)) { return $candidate } }

    $uninstallRoots = @(
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($entry in (Get-ItemProperty $uninstallRoots -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -like 'KiCad*' })) {
        $icon = [string]$entry.DisplayIcon
        if ($icon) {
            $iconPath = $icon.Trim('"').Split(',')[0]
            if (Test-Path -LiteralPath $iconPath) {
                if ([IO.Path]::GetFileName($iconPath) -ieq 'kicad.exe') { return $iconPath }
                $nearby = Join-Path (Split-Path $iconPath) 'kicad.exe'
                if (Test-Path -LiteralPath $nearby) { return $nearby }
            }
        }
        if ($entry.InstallLocation) {
            $nearby = Join-Path ([string]$entry.InstallLocation) 'bin\kicad.exe'
            if (Test-Path -LiteralPath $nearby) { return $nearby }
        }
    }

    $searchRoots = @(
        (Join-Path $env:ProgramFiles 'KiCad'),
        (Join-Path $env:LOCALAPPDATA 'Programs'),
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages')
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    foreach ($searchRoot in $searchRoots) {
        $found = Get-ChildItem -LiteralPath $searchRoot -Filter kicad.exe -File -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
        if ($found) { return $found }
    }
    return $null
}
function Install-WingetPackage([string]$Id,[string]$Label) {
    Write-Output "Checking $Label..."
    & winget.exe install --id $Id --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
    if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne -1978335189) { throw "Could not install $Label with winget (exit code $LASTEXITCODE)." }
}
if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) { throw 'Windows Package Manager (winget) is required. Install App Installer from Microsoft, then retry.' }

$KiCad = Find-KiCadPath
if (-not $KiCad) { Install-WingetPackage 'KiCad.KiCad' 'KiCad'; $env:Path += ';C:\Program Files\KiCad\10.0\bin;C:\Program Files\KiCad\9.0\bin' }
$KiCad = Find-KiCadPath
if (-not $KiCad) {
    $wingetState = (& winget.exe list --id KiCad.KiCad --exact --accept-source-agreements 2>&1 | Out-String).Trim()
    throw "KiCad installation completed but kicad.exe could not be located in system, per-user, registry, or Winget locations. Winget reports: $wingetState"
}

$Python = Find-CommandPath @('python.exe','py.exe')
if (-not $Python) { Install-WingetPackage 'Python.Python.3.12' 'Python 3.12'; $Python = Find-CommandPath @('python.exe','py.exe') }
if (-not $Python) { $Python = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Programs\Python') -Filter python.exe -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName }
if (-not $Python) { throw 'Python was installed but could not be located.' }

$Ollama = Find-CommandPath @('ollama.exe')
if (-not $Ollama) { Install-WingetPackage 'Ollama.Ollama' 'Ollama'; $env:Path += ";$env:LOCALAPPDATA\Programs\Ollama"; $Ollama = Find-CommandPath @('ollama.exe') }
if (-not $Ollama) { $Ollama = Join-Path $env:LOCALAPPDATA 'Programs\Ollama\ollama.exe' }
if (-not (Test-Path $Ollama)) { throw 'Ollama was installed but ollama.exe could not be located.' }

$VenvPython = Join-Path $Root '.venv\Scripts\python.exe'
$VenvPythonw = Join-Path $Root '.venv\Scripts\pythonw.exe'
if (-not (Test-Path $VenvPython)) { & $Python -m venv (Join-Path $Root '.venv'); if ($LASTEXITCODE -ne 0) { throw 'Python could not create the KiCad AI Rig (8B) environment.' } }
if (-not (Test-Path $VenvPythonw)) { throw 'The windowless Python launcher is missing from the KiCad AI Rig environment.' }
& $VenvPython -m pip install --disable-pip-version-check --upgrade pip skidl
if ($LASTEXITCODE -ne 0) { throw 'SKiDL could not be installed.' }
& $VenvPython -m py_compile $Server
if ($LASTEXITCODE -ne 0) { throw 'The KiCad AI Rig web application failed its installation validation.' }

$OllamaLog = Join-Path $Root 'ollama-serve.log'
$OllamaErrorLog = Join-Path $Root 'ollama-serve-error.log'
$PullLog = Join-Path $Root 'ollama-pull.log'
$PullErrorLog = Join-Path $Root 'ollama-pull-error.log'
function Get-OllamaState {
    try {
        $response = Invoke-RestMethod 'http://127.0.0.1:11434/api/tags' -TimeoutSec 5
        return [pscustomobject]@{ Ready = $true; Models = @($response.models) }
    } catch {
        return [pscustomobject]@{ Ready = $false; Models = @() }
    }
}
$ollamaState = Get-OllamaState
if (-not $ollamaState.Ready) {
    Remove-Item $OllamaLog,$OllamaErrorLog -Force -ErrorAction SilentlyContinue
    Start-Process -FilePath $Ollama -ArgumentList 'serve' -WindowStyle Hidden -RedirectStandardOutput $OllamaLog -RedirectStandardError $OllamaErrorLog
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $ollamaState = Get-OllamaState
        if ($ollamaState.Ready) { break }
    }
}
if (-not $ollamaState.Ready) {
    $detail = if (Test-Path $OllamaErrorLog) { (Get-Content $OllamaErrorLog -Tail 3 -ErrorAction SilentlyContinue | Out-String).Trim() } else { '' }
    throw "The local Ollama service did not start. $detail Review $OllamaErrorLog"
}
$hasModel = @($ollamaState.Models | ForEach-Object { $_.name }) -contains 'qwen3:8b'
if (-not $hasModel) {
    Write-Output 'Downloading the local Qwen3 8B engineering assistant...'
    Remove-Item $PullLog,$PullErrorLog -Force -ErrorAction SilentlyContinue
    $pull = Start-Process -FilePath $Ollama -ArgumentList @('pull','qwen3:8b') -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput $PullLog -RedirectStandardError $PullErrorLog
    $ollamaState = Get-OllamaState
    $hasModel = $ollamaState.Ready -and (@($ollamaState.Models | ForEach-Object { $_.name }) -contains 'qwen3:8b')
    if ($pull.ExitCode -ne 0 -or -not $hasModel) {
        $detail = if (Test-Path $PullErrorLog) { (Get-Content $PullErrorLog -Tail 4 -ErrorAction SilentlyContinue | Out-String).Trim() } else { '' }
        if (-not $detail -and (Test-Path $PullLog)) { $detail = (Get-Content $PullLog -Tail 4 -ErrorAction SilentlyContinue | Out-String).Trim() }
        throw "Qwen3 8B could not be downloaded by Ollama. Verify that the VM has internet access and at least 6 GB of free space, then retry. $detail Log: $PullErrorLog"
    }
}

$Symbols = Get-ChildItem (Split-Path (Split-Path $KiCad)) -Directory -Filter symbols -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.FullName -like '*share\kicad\symbols' } | Select-Object -First 1 -ExpandProperty FullName
if (-not $Symbols) { throw 'KiCad symbol libraries could not be located after installation.' }
$Config = @{ projects = $Projects; kicad = $KiCad; symbols = $Symbols; ollama = $Ollama; model = 'qwen3:8b'; rig_feature_version = $RigFeatureVersion; installed = (Get-Date).ToString('o') } | ConvertTo-Json
Set-Content -LiteralPath (Join-Path $Root 'config.json') -Value $Config -Encoding UTF8
Set-Content -LiteralPath $Marker -Value $Config -Encoding UTF8

$ProtocolLauncher = Join-Path $Root 'Open-KiCad-AI-Project.ps1'
$protocolScript = @'
param([Parameter(Mandatory=$true)][string]$Uri)
$ErrorActionPreference = 'Stop'
$root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\KiCad-AI-Rig'
$config = Get-Content -LiteralPath (Join-Path $root 'config.json') -Raw | ConvertFrom-Json
$parsed = [Uri]$Uri
$projectName = [Uri]::UnescapeDataString($parsed.AbsolutePath.Trim('/'))
if ([string]::IsNullOrWhiteSpace($projectName) -or $projectName -match '[\\/:*?"<>|]') { exit 2 }
$projectRoot = [IO.Path]::GetFullPath([string]$config.projects)
$folder = [IO.Path]::GetFullPath((Join-Path $projectRoot $projectName))
if (-not $folder.StartsWith($projectRoot, [StringComparison]::OrdinalIgnoreCase) -or -not (Test-Path -LiteralPath $folder -PathType Container)) { exit 3 }
$schematic = Get-ChildItem -LiteralPath $folder -Filter '*.kicad_sch' -File | Select-Object -First 1
$board = Get-ChildItem -LiteralPath $folder -Filter '*.kicad_pcb' -File | Select-Object -First 1
$project = Get-ChildItem -LiteralPath $folder -Filter '*.kicad_pro' -File | Select-Object -First 1
$bin = Split-Path -Parent ([string]$config.kicad)
if ((Test-Path -LiteralPath (Join-Path $folder 'board-spec.json')) -and $board) { Start-Process -FilePath (Join-Path $bin 'pcbnew.exe') -ArgumentList ('"' + $board.FullName + '"'); exit 0 }
if ($schematic) { Start-Process -FilePath (Join-Path $bin 'eeschema.exe') -ArgumentList ('"' + $schematic.FullName + '"'); exit 0 }
if ($board) { Start-Process -FilePath (Join-Path $bin 'pcbnew.exe') -ArgumentList ('"' + $board.FullName + '"'); exit 0 }
if ($project) { Start-Process -FilePath ([string]$config.kicad) -ArgumentList ('"' + $project.FullName + '"'); exit 0 }
exit 4
'@
Set-Content -LiteralPath $ProtocolLauncher -Value $protocolScript -Encoding UTF8
$ProtocolRoot = 'HKCU:\Software\Classes\hyperbridge-kicad'
New-Item -Path $ProtocolRoot -Force | Out-Null
Set-Item -Path $ProtocolRoot -Value 'URL:HyperBridge KiCad Project'
New-ItemProperty -Path $ProtocolRoot -Name 'URL Protocol' -Value '' -PropertyType String -Force | Out-Null
$ProtocolCommand = Join-Path $ProtocolRoot 'shell\open\command'
New-Item -Path $ProtocolCommand -Force | Out-Null
$ProtocolValue = 'powershell.exe -NoLogo -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "' + $ProtocolLauncher + '" "%1"'
Set-Item -Path $ProtocolCommand -Value $ProtocolValue

$OllamaTaskName = 'HyperBridge Ollama Service'
$OllamaHiddenLauncher = Join-Path $Root 'Run-Ollama-Hidden.vbs'
$escapedOllama = ([string]$Ollama).Replace('"','""')
$ollamaVbs = @"
Set shell = CreateObject("WScript.Shell")
exitCode = shell.Run("""$escapedOllama"" serve", 0, True)
WScript.Quit exitCode
"@
Set-Content -LiteralPath $OllamaHiddenLauncher -Value $ollamaVbs -Encoding ASCII
$OllamaTaskAction = New-ScheduledTaskAction -Execute (Join-Path $env:SystemRoot 'System32\wscript.exe') -Argument ('"' + $OllamaHiddenLauncher + '"') -WorkingDirectory $Root
$OllamaLogonTrigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:COMPUTERNAME\$env:USERNAME"
$OllamaRepairTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddSeconds(5)
$OllamaPrincipal = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Limited
$OllamaTaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $OllamaTaskName -Action $OllamaTaskAction -Trigger @($OllamaLogonTrigger,$OllamaRepairTrigger) -Principal $OllamaPrincipal -Settings $OllamaTaskSettings -Description 'Runs Ollama locally and invisibly for HyperBridge AI rigs.' -Force | Out-Null

$TaskName = 'HyperBridge KiCad AI Rig (8B)'
$TaskAction = New-ScheduledTaskAction -Execute $VenvPythonw -Argument ('"' + $Server + '" --host 127.0.0.1 --port 8095') -WorkingDirectory $Root
$TaskTrigger = New-ScheduledTaskTrigger -AtLogOn -User "$env:COMPUTERNAME\$env:USERNAME"
$TaskRepairTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddSeconds(14)
$TaskPrincipal = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Limited
$TaskSettings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $TaskName -Action $TaskAction -Trigger @($TaskTrigger,$TaskRepairTrigger) -Principal $TaskPrincipal -Settings $TaskSettings -Description 'Runs the local KiCad AI Rig (8B) web interface.' -Force | Out-Null

Remove-Item (Join-Path $RigSetup 'KiCad AI Rig.lnk'),(Join-Path $Desktop 'KiCad AI Rig.html') -Force -ErrorAction SilentlyContinue
$HiddenLauncher = Join-Path $Root 'Launch-KiCad-AI-Rig.vbs'
$escapedLauncher = $Launcher.Replace('"','""')
$vbs = @"
Set shell = CreateObject("WScript.Shell")
shell.Run "powershell.exe -NoLogo -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File ""$escapedLauncher""", 0, False
"@
Set-Content -LiteralPath $HiddenLauncher -Value $vbs -Encoding ASCII
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $RigSetup 'KiCad AI Rig (8B).lnk'))
$link.TargetPath = (Join-Path $env:SystemRoot 'System32\wscript.exe')
$link.Arguments = '"' + $HiddenLauncher + '"'
$link.WorkingDirectory = $Root
$link.IconLocation = "$KiCad,0"
$link.WindowStyle = 7
$link.Save()

$html = '<!doctype html><meta charset="utf-8"><title>KiCad AI Rig (8B)</title><meta http-equiv="refresh" content="0;url=http://127.0.0.1:8095/"><p>Opening <a href="http://127.0.0.1:8095/">KiCad AI Rig (8B)</a>...</p>'
Set-Content -LiteralPath (Join-Path $Desktop 'KiCad AI Rig (8B).html') -Value $html -Encoding UTF8
$ready = $false
for ($i = 0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 500
    try { if ((Invoke-WebRequest 'http://127.0.0.1:8095/health' -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) { $ready = $true; break } } catch {}
}
if (-not $ready) { throw 'The persistent KiCad AI Rig (8B) server did not start from Task Scheduler. Open Desktop\Rig Setup\KiCad AI Rig (8B) once from the VM desktop.' }
Write-Output 'KiCad AI Rig (8B) is installed. Open its HTML page or Desktop\Rig Setup\KiCad AI Rig (8B).'
