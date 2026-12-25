# Приглашения. Ключ владельца лежит в профиле Windows, зашифрованный, его сохранил Deploy.ps1.
#   .\Invite.ps1              код для одного человека на 14 дней
#   .\Invite.ps1 -People 5    один код на пятерых
#   .\Invite.ps1 -List        сколько людей и какие коды действуют
#   .\Invite.ps1 -Remove ID   забрать код и выйти всем, кто по нему вошёл
[CmdletBinding()]
param([int]$People = 1, [int]$Days = 14, [switch]$List, [string]$Remove)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$k = Import-Clixml (Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'ghoulcloud-owner\server-owner.xml')
$h = @{ Authorization = 'Bearer ' + (New-Object Net.NetworkCredential('', $k.Admin)).Password }
if ($List) {
  $r = Invoke-RestMethod "$($k.Url)/v1/admin" -Headers $h
  "Людей: $($r.users) из $($r.maxUsers), сейчас с активным входом: $($r.sessions)"
  $r.invites | Format-Table @{ n = 'ID'; e = 'id' }, @{ n = 'Осталось мест'; e = 'left' }, @{ n = 'До'; e = { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$_.until).LocalDateTime.ToString('dd.MM.yyyy') } }, @{ n = 'Для кого'; e = 'label' }, @{ n = 'Вошли'; e = 'joined' }
} elseif ($Remove) {
  $r = Invoke-RestMethod "$($k.Url)/v1/admin/invites?id=$([uri]::EscapeDataString($Remove))" -Method Delete -Headers $h
  "Убрано людей: $($r.removed)"
} else {
  $r = Invoke-RestMethod "$($k.Url)/v1/admin/invites" -Method Post -Headers $h -Body (@{ uses = $People; days = $Days } | ConvertTo-Json) -ContentType 'application/json'
  "Код приглашения: $($r.invite)"
  "Людей: $($r.uses), дней: $($r.days), ID: $($r.id)"
}
