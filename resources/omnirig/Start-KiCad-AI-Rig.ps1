$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\KiCad-AI-Rig'
$Python = Join-Path $Root '.venv\Scripts\pythonw.exe'
$Server = Join-Path $Root 'kicad-ai-server.py'
$Log = Join-Path $Root 'kicad-ai-server.log'
$TaskName = 'HyperBridge KiCad AI Rig (8B)'

if (-not (Test-Path $Python)) { throw 'KiCad AI Rig (8B) Python environment is missing. Reinstall the rig from HyperBridge.' }
if (-not (Test-Path $Server)) { throw 'KiCad AI Rig (8B) server is missing. Reinstall the rig from HyperBridge.' }

$ready = $false
try { $ready = (Invoke-WebRequest 'http://127.0.0.1:8095/health' -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200 } catch {}
if (-not $ready) {
    if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
        Start-ScheduledTask -TaskName $TaskName
    } else {
        Start-Process -FilePath $Python -ArgumentList @($Server, '--host', '127.0.0.1', '--port', '8095') -WorkingDirectory $Root -WindowStyle Hidden
    }
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 500
        try { if ((Invoke-WebRequest 'http://127.0.0.1:8095/health' -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) { $ready = $true; break } } catch {}
    }
}
if (-not $ready) { throw "KiCad AI Rig (8B) did not start. Review $Log" }
Start-Process 'http://127.0.0.1:8095/'
