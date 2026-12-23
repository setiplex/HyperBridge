$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Rigify'
$Workspace = Join-Path $Root 'Rigify Workspace.blend'
$Script = Join-Path $Root 'hyperbridge-rigify.py'
$GpuDeviceFile = Join-Path $Root 'gpu-device.txt'
$Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation" -Filter blender.exe -File -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $Blender -or -not (Test-Path $Script) -or -not (Test-Path $GpuDeviceFile)) {
    Add-Type -AssemblyName PresentationFramework
    [System.Windows.MessageBox]::Show('Rigify is incomplete. Run the Rigify AI Rig installation again.','HyperBridge - Rigify','OK','Error') | Out-Null
    exit 1
}
$GpuDevice = (Get-Content -LiteralPath $GpuDeviceFile -Raw).Trim()
$arguments = @('--gpu-backend', 'vulkan', '--gpu-device', $GpuDevice, '--gpu-device-no-fallback')
if (Test-Path $Workspace) { $arguments += $Workspace }
$arguments += @('--python', $Script)
Start-Process -FilePath $Blender.FullName -ArgumentList $arguments -WorkingDirectory $Root

