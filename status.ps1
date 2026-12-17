param([switch]$Watch)
$ErrorActionPreference = 'Stop'
$path = Join-Path $PSScriptRoot '.vercel/cron-check.dpapi'
$secret = if (Test-Path -LiteralPath $path) {
    Get-Content -LiteralPath $path | ConvertTo-SecureString
} else {
    Read-Host 'Production cron secret' -AsSecureString
}
do {
    try {
        $report = Invoke-RestMethod 'https://discord-openrouter-bot.vercel.app/api/health' -Authentication Bearer -Token $secret -MaximumRedirection 0 -TimeoutSec 20
        $report | ConvertTo-Json -Depth 10
        if ($report.scheduler.stale -or !$report.scheduler.covered) {
            Write-Warning 'Check the refresh logs and scheduled coverage.'
        }
    } catch {
        if (!$Watch) { throw }
        Write-Warning 'Health endpoint unavailable.'
    }
    if ($Watch) { Start-Sleep -Seconds 60 }
} while ($Watch)
