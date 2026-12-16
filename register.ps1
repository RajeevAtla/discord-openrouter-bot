$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (-not $env:DISCORD_GUILD_ID) {
        $env:DISCORD_GUILD_ID = Read-Host 'Discord server ID'
    }
    $env:DISCORD_BOT_TOKEN = Read-Host 'Discord bot token' -MaskInput
    cargo run --locked --bin register
    if ($LASTEXITCODE -ne 0) { throw 'Registration failed' }
} finally {
    Remove-Item Env:DISCORD_BOT_TOKEN -ErrorAction SilentlyContinue
    Pop-Location
}
