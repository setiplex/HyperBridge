param(
    [Parameter(Mandatory=$true)][string]$InputPath,
    [Parameter(Mandatory=$true)][string]$OutputPath
)
$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Rigify\TokenRig'
$Repo = Join-Path $Root 'SkinTokens'
$Python = Join-Path $Root '.venv\Scripts\python.exe'
if (-not (Test-Path (Join-Path $Root 'ready.txt')) -or -not (Test-Path $Python)) {
    throw 'TokenRig is not installed. Run the Rigify OmniRig installer again.'
}
if (-not (Test-Path $InputPath)) { throw 'The selected GLB file does not exist.' }
$OutputDirectory = [IO.Path]::GetDirectoryName($OutputPath)
$OutputStem = [IO.Path]::GetFileNameWithoutExtension($OutputPath)
$WorkingOutput = [IO.Path]::Combine($OutputDirectory, $OutputStem + '.tokenrig-working.glb')
$AnimatedOutput = [IO.Path]::Combine($OutputDirectory, $OutputStem + '.animated.glb')
Remove-Item -LiteralPath $WorkingOutput,$AnimatedOutput -Force -ErrorAction SilentlyContinue
$MotionScript = Join-Path (Split-Path $Root -Parent) 'tokenrig-motion-pack.py'
$Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation" -Filter blender.exe -File -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $Blender -or -not (Test-Path $MotionScript)) { throw 'The TokenRig motion-pack files are incomplete.' }
$RestartTasks = [Collections.Generic.List[string]]::new()
function Stop-ManagedAiService([string]$Pattern, [string]$TaskName) {
    $processes = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like $Pattern }
    if ($processes) {
        if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
            $RestartTasks.Add($TaskName)
            Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
        }
        $processes | Sort-Object ParentProcessId | ForEach-Object { & taskkill.exe /PID $_.ProcessId /T /F 2>$null | Out-Null }
    }
}
# TokenRig needs a large commit reservation while loading its CUDA model. Release
# managed image services first, rather than allowing Windows to fail with error 1455.
Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
    $_.Name -match 'python' -and ($_.CommandLine -like '*SkinTokens*demo.py*' -or $_.CommandLine -like '*tokenrig-working.glb*' -or $_.CommandLine -like '*bpy_server.py*')
} | ForEach-Object { & taskkill.exe /PID $_.ProcessId /T /F 2>$null | Out-Null }
Stop-ManagedAiService '*Trellis-2-Windows*' 'HyperBridge Trellis 2 Web'
Stop-ManagedAiService '*flux2-klein-server.py*' 'HyperBridge Flux 2 Klein (4B)'
for ($wait = 0; $wait -lt 20; $wait++) {
    $remaining = Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like '*Trellis-2-Windows*' -or $_.CommandLine -like '*flux2-klein-server.py*' }
    if (-not $remaining) { break }
    Start-Sleep -Seconds 1
}
$os = Get-CimInstance Win32_OperatingSystem
$page = Get-CimInstance Win32_PageFileUsage | Measure-Object AllocatedBaseSize -Sum
$commitCapacityGb = [math]::Round(($os.TotalVisibleMemorySize / 1MB) + ($page.Sum / 1024), 1)
$freePhysicalGb = [math]::Round($os.FreePhysicalMemory / 1MB, 1)
$freeCommitGb = [math]::Round($os.FreeVirtualMemory / 1MB, 1)
if ($freePhysicalGb -lt 10 -or $freeCommitGb -lt 25) {
    foreach ($task in $RestartTasks | Select-Object -Unique) { Start-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue }
    throw "TokenRig needs 10 GB of physical RAM and 25 GB of commit capacity after pausing managed AI services. Available: $freePhysicalGb GB physical, $freeCommitGb GB commit (total commit capacity: $commitCapacityGb GB)."
}
try {
    Push-Location $Repo
    try {
        & $Python demo.py --input $InputPath --output $WorkingOutput --use_transfer --use_postprocess
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path $WorkingOutput)) { throw 'TokenRig did not create a rigged GLB.' }
    } finally { Pop-Location }
    & $Blender.FullName --background --python $MotionScript -- $WorkingOutput $AnimatedOutput
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $AnimatedOutput)) {
        throw 'The character did not pass automatic skeleton, skin-weight, and motion safety checks.'
    }
    Move-Item -LiteralPath $AnimatedOutput -Destination $OutputPath -Force
} finally {
    Remove-Item -LiteralPath $WorkingOutput,$AnimatedOutput -Force -ErrorAction SilentlyContinue
    Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
        $_.Name -match 'python' -and ($_.CommandLine -like '*SkinTokens*demo.py*' -or $_.CommandLine -like '*tokenrig-working.glb*' -or $_.CommandLine -like '*bpy_server.py*')
    } | ForEach-Object { & taskkill.exe /PID $_.ProcessId /T /F 2>$null | Out-Null }
    foreach ($task in $RestartTasks | Select-Object -Unique) {
        Start-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
    }
}
Write-Output $OutputPath
