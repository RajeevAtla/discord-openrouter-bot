$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $env:DISCORD_BOT_TOKEN = Read-Host 'Discord bot token' -MaskInput
    cargo run --locked --bin register
    if ($LASTEXITCODE -ne 0) { throw 'Registration failed' }
} finally {
    Remove-Item Env:DISCORD_BOT_TOKEN -ErrorAction SilentlyContinue
    Pop-Location
}
