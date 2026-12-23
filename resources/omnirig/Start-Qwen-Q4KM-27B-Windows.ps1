$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Qwen-Q4KM-27B-Windows'
$TaskName = 'HyperBridge Qwen Q4_K_M 27B Windows'
$Model = Join-Path $Root 'models\Qwen3.8-27B-Q4_K_M.gguf'
if (-not (Test-Path -LiteralPath $Model)) { throw 'The Qwen3.8-27B Q4_K_M model is missing. Reinstall this rig from OmniRig.' }
try {
    if ((Invoke-WebRequest 'http://127.0.0.1:8787/health' -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) {
        Start-Process 'http://127.0.0.1:8787/'
        exit 0
    }
} catch {}
$task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if (-not $task) { throw 'The Qwen 27B background service is missing. Reinstall this rig from OmniRig.' }
if ($task.State -eq 'Running') { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500 }
Start-ScheduledTask -TaskName $TaskName
for ($attempt = 0; $attempt -lt 240; $attempt++) {
    try {
        if ((Invoke-WebRequest 'http://127.0.0.1:8787/health' -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200) {
            Start-Process 'http://127.0.0.1:8787/'
            exit 0
        }
    } catch {}
    Start-Sleep -Seconds 1
}
throw 'Qwen 27B did not finish loading within four minutes. Check Task Scheduler history and available RAM/VRAM.'
