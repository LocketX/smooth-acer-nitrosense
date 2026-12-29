# Installs the helper that lets Smooth switch an Acer Nitro's performance profile, or removes it with -Uninstall.
#
# What it does, all of it undone by -Uninstall:
#   - copies smooth-nitro-helper.exe to "C:\Program Files\Smooth Nitro Helper", where only administrators can change it
#   - adds a scheduled task "Smooth Nitro Helper" that starts it with Windows, as SYSTEM
# Only the account that starts this script (and administrators) can talk to the helper.
param([switch]$Uninstall, [string]$UserSid, [switch]$Elevated)

$ErrorActionPreference = 'Stop'
$Name = 'Smooth Nitro Helper'
$Folder = Join-Path $env:ProgramFiles $Name
$Exe = Join-Path $Folder 'smooth-nitro-helper.exe'
$Source = Join-Path $PSScriptRoot 'smooth-nitro-helper.exe'

$me = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $UserSid) { $UserSid = $me.User.Value }
if ($UserSid -notmatch '^S-1-(5-21|12-1)(-\d{1,10}){4}$') { throw "Not the account of a person: $UserSid" }

if (-not ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    if ($Elevated) { throw 'Administrator rights are needed.' }
    # The account is noted before asking for administrator rights: those may belong to somebody else.
    $again = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -UserSid $UserSid -Elevated"
    if ($Uninstall) { $again += ' -Uninstall' }
    $p = Start-Process powershell.exe -Verb RunAs -Wait -PassThru -ArgumentList $again
    if ($p.ExitCode -eq 0) { Write-Host 'Done.' } else { Write-Host "It did not work (code $($p.ExitCode))." }
    exit $p.ExitCode
}

function Remove-Task {
    if (Get-ScheduledTask -TaskName $Name -TaskPath '\' -ErrorAction SilentlyContinue) {
        Stop-ScheduledTask -TaskName $Name -TaskPath '\'
        Unregister-ScheduledTask -TaskName $Name -TaskPath '\' -Confirm:$false
    }
    # The file stays locked until the program is really gone.
    foreach ($i in 1..50) {
        if (-not (Get-Process -Name 'smooth-nitro-helper' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe })) { return }
        Start-Sleep -Milliseconds 100
    }
    throw 'The old helper does not stop.'
}

try {
    if ($Uninstall) {
        Remove-Task
        if (Test-Path -LiteralPath $Exe) { Remove-Item -LiteralPath $Exe }
        if ((Test-Path -LiteralPath $Folder) -and -not (Get-ChildItem -LiteralPath $Folder -Force)) { Remove-Item -LiteralPath $Folder }
        Write-Host 'The helper is removed.'
    } else {
        if (-not (Test-Path -LiteralPath $Source)) { throw "Not found: $Source" }
        Remove-Task
        New-Item -ItemType Directory -Force -Path $Folder | Out-Null
        Copy-Item -LiteralPath $Source -Destination $Exe -Force

        $action = New-ScheduledTaskAction -Execute "`"$Exe`"" -Argument "--serve $UserSid"
        $trigger = New-ScheduledTaskTrigger -AtStartup
        $principal = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -LogonType ServiceAccount -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
        Register-ScheduledTask -TaskName $Name -TaskPath '\' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Description 'Lets Smooth read an Acer Nitro and choose its performance profile.' | Out-Null
        Start-ScheduledTask -TaskName $Name -TaskPath '\'

        $listens = $false
        foreach ($i in 1..50) {
            if ([IO.Directory]::GetFiles('\\.\pipe\') -contains '\\.\pipe\smooth-nitro') { $listens = $true; break }
            Start-Sleep -Milliseconds 100
        }
        if (-not $listens) { throw 'The helper is installed but does not listen.' }
        Write-Host 'The helper is installed and running.'
    }
    if ($Elevated) { Start-Sleep -Seconds 2 }
} catch {
    Write-Host "Failed: $($_.Exception.Message)" -ForegroundColor Red
    if ($Elevated) { Start-Sleep -Seconds 15 }
    exit 1
}
