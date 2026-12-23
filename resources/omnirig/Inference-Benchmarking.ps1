$ErrorActionPreference = 'Stop'
$Model = 'gpt-oss:20b'
$Uri = 'http://127.0.0.1:11434/api/generate'
$Prompt = 'Explain in practical terms how virtualization isolates CPU, memory, storage, and devices. Give exactly five concise bullet points.'

function Invoke-OllamaTest([string]$Text, [int]$Predict = 220) {
    $body = @{ model = $Model; prompt = $Text; stream = $false; options = @{ num_predict = $Predict } } | ConvertTo-Json -Depth 4
    Invoke-RestMethod -Method Post -Uri $Uri -ContentType 'application/json' -Body $body -TimeoutSec 900
}

function Get-Rate($Count, $Duration) {
    if (-not $Duration) { return 0.0 }
    [double]$Count / ([double]$Duration / 1000000000.0)
}

Clear-Host
Write-Host ('=' * 66) -ForegroundColor Cyan
Write-Host ' INFERENCE BENCHMARKING · Ollama' -ForegroundColor White
Write-Host ('=' * 66) -ForegroundColor Cyan
Write-Host "Model: $Model"
Write-Host 'Warm-up: loading model and preparing GPU…' -ForegroundColor Yellow

try {
    $null = Invoke-OllamaTest 'Reply with only the word ready.' 12
    $runs = @()
    1..3 | ForEach-Object {
        Write-Host "`nRunning measured test $_ of 3…" -ForegroundColor Yellow
        $result = Invoke-OllamaTest $Prompt
        $row = [pscustomobject]@{
            PromptTokens = [int]$result.prompt_eval_count
            PromptRate   = Get-Rate $result.prompt_eval_count $result.prompt_eval_duration
            OutputTokens = [int]$result.eval_count
            OutputRate   = Get-Rate $result.eval_count $result.eval_duration
            LoadSeconds  = [double]$result.load_duration / 1000000000.0
            TotalSeconds = [double]$result.total_duration / 1000000000.0
        }
        $runs += $row
        Write-Host ('  Prompt processing : {0:N2} tokens/sec ({1} tokens)' -f $row.PromptRate, $row.PromptTokens)
        Write-Host ('  Token generation  : {0:N2} tokens/sec ({1} tokens)' -f $row.OutputRate, $row.OutputTokens)
        Write-Host ('  Model load time   : {0:N3} sec' -f $row.LoadSeconds)
        Write-Host ('  Total response    : {0:N3} sec' -f $row.TotalSeconds)
    }
    Write-Host "`n$('-' * 66)" -ForegroundColor Cyan
    Write-Host ' THREE-RUN AVERAGE' -ForegroundColor White
    Write-Host ('-' * 66) -ForegroundColor Cyan
    Write-Host ('Prompt processing : {0:N2} tokens/sec' -f (($runs | Measure-Object PromptRate -Average).Average))
    Write-Host ('Token generation  : {0:N2} tokens/sec' -f (($runs | Measure-Object OutputRate -Average).Average))
    Write-Host ('Model load time   : {0:N3} sec' -f (($runs | Measure-Object LoadSeconds -Average).Average))
    Write-Host ('Total response    : {0:N3} sec' -f (($runs | Measure-Object TotalSeconds -Average).Average))
    Write-Host ('=' * 66) -ForegroundColor Cyan
} catch {
    Write-Host "`nBenchmark failed: $($_.Exception.Message)" -ForegroundColor Red
}

Write-Host "`nPress Enter to close." -ForegroundColor DarkGray
[void](Read-Host)
