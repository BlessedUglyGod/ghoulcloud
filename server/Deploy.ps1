# Publishes the sign-in server on Cloudflare Workers Free. Run it yourself: it asks for your
# SoundCloud keys in this window and sends them straight to Cloudflare. Nothing is written in plain text.
#   .\Deploy.ps1            first time
#   .\Deploy.ps1 -CodeOnly  new server code, keys stay as they are
[CmdletBinding()]
param([switch]$CodeOnly, [string]$Wrangler = "$PSScriptRoot\node_modules\wrangler\bin\wrangler.js")
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$OutputEncoding = New-Object Text.UTF8Encoding($false)
if (-not (Test-Path $Wrangler)) { throw "Не нашёл wrangler: $Wrangler. Выполни в папке server: npm install --no-save wrangler" }
$keep = Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'ghoulcloud-owner\server-owner.xml'
function Invoke-Wrangler { & node $Wrangler @args; if ($LASTEXITCODE) { throw "wrangler $($args[0]): код $LASTEXITCODE" } }
function New-Key([int]$n) {
  $b = New-Object byte[] $n; $r = [Security.Cryptography.RandomNumberGenerator]::Create(); $r.GetBytes($b); $r.Dispose()
  [Convert]::ToBase64String($b)
}
function Get-Plain([Security.SecureString]$s) { (New-Object Net.NetworkCredential('', $s)).Password }
# The value goes through the pipe, so it is in no command line, history or file.
function Set-Secret([string]$name, [string]$value) {
  if (-not $value.Trim()) { throw "$name пустой. Запусти скрипт ещё раз." }
  $value.Trim() | & node $Wrangler secret put $name | Out-Null
  if ($LASTEXITCODE) { throw "Не удалось сохранить $name" }
  Write-Host "  $name сохранён в Cloudflare"
}
$env:WRANGLER_SEND_METRICS = 'false'; $env:WRANGLER_HIDE_BANNER = 'true'
Push-Location $PSScriptRoot
try {
  # The Cloudflare page waits two minutes. Whoever was slower just presses Enter.
  while ((& node $Wrangler whoami | Out-String) -match 'not (authenticated|logged in)') {
    Read-Host 'Нажми Enter, откроется страница Cloudflare. Войди и нажми там Allow' | Out-Null
    & node $Wrangler login --scopes account:read user:read workers:write workers_scripts:write
  }
  Write-Host 'Публикую сервер на бесплатном тарифе...'
  # Cloudflare may ask here for the name of your free workers.dev address. The answer goes to a file as well.
  $log = Join-Path $env:TEMP "ghoulcloud-deploy-$PID.txt"
  $env:WRANGLER_OUTPUT_FILE_PATH = $log
  Invoke-Wrangler deploy
  $url = [regex]::Match([IO.File]::ReadAllText($log), '[\w.-]+\.workers\.dev').Value
  Remove-Item $log
  if (-not $url) { throw 'Cloudflare не назвал адрес сервера' }
  $url = "https://$url"
  Write-Host "Адрес сервера: $url"
  if (-not $CodeOnly) {
    # Only what is missing is asked for, so an interrupted run can simply be started again.
    $have = @((& node $Wrangler secret list | Out-String | ConvertFrom-Json) | ForEach-Object { $_.name })
    if ($have -notcontains 'BROKER_KEY') { Set-Secret 'BROKER_KEY' (New-Key 32) }
    if ($have -notcontains 'ADMIN_KEY' -or -not (Test-Path $keep)) {
      $admin = (New-Key 32) -replace '[+/=]', 'x'
      Set-Secret 'ADMIN_KEY' $admin
      New-Item -ItemType Directory -Force (Split-Path $keep) | Out-Null
      # Encrypted by Windows for this user.
      @{ Url = $url; Admin = (ConvertTo-SecureString $admin -AsPlainText -Force) } | Export-Clixml $keep
    }
    if ($have -notcontains 'SC_REDIRECT') { Set-Secret 'SC_REDIRECT' "$url/callback" }
    if ($have -notcontains 'CONTACT') { Set-Secret 'CONTACT' (Read-Host 'Как с тобой связаться (увидят друзья на странице приватности), например ник в Discord') }
    if ($have -notcontains 'SC_CLIENT_ID' -or $have -notcontains 'SC_CLIENT_SECRET') {
      Write-Host 'Теперь ключи SoundCloud со страницы https://soundcloud.com/you/apps'
      Set-Secret 'SC_CLIENT_ID' (Read-Host 'Client ID')
      Set-Secret 'SC_CLIENT_SECRET' (Get-Plain (Read-Host 'Client secret, на экране не виден' -AsSecureString))
    }
    Write-Host ''
    Write-Host 'ОСТАЛОСЬ: на странице https://soundcloud.com/you/apps впиши в поле Redirect URI точно этот адрес:'
    Write-Host "  $url/callback"
  }
  $health = Invoke-RestMethod "$url/health" -TimeoutSec 20
  Write-Host "Сервер отвечает: $($health.ok)"
  Set-Content -Encoding ascii (Join-Path (Split-Path $PSScriptRoot) 'service.json') "{`"server`":`"$url`"}"
} finally { Pop-Location }
