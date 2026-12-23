param([switch]$NoBrowser)
$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Flux-2-Klein-4B'
$Python = Join-Path $Root 'venv\Scripts\pythonw.exe'
$Server = Join-Path $Root 'flux2-klein-server.py'
$Log = Join-Path $Root 'flux2-klein.log'
if (-not (Test-Path $Python) -or -not (Test-Path $Server)) { throw 'Flux 2 Klein (4B) is incomplete. Install its AI Rig again.' }
$listening = Get-NetTCPConnection -LocalPort 8090 -State Listen -ErrorAction SilentlyContinue
if (-not $listening) {
    Start-Process -FilePath $Python -ArgumentList @($Server, '--host', '0.0.0.0', '--port', '8090') -WorkingDirectory $Root -WindowStyle Hidden -RedirectStandardOutput $Log -RedirectStandardError (Join-Path $Root 'flux2-klein-error.log')
    for ($i=0; $i -lt 180; $i++) { Start-Sleep -Seconds 1; if (Get-NetTCPConnection -LocalPort 8090 -State Listen -ErrorAction SilentlyContinue) { break } }
}
if (-not $NoBrowser) { Start-Process 'http://127.0.0.1:8090/' }
