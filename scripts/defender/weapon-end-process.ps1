# Ends one process, and only that one. An administrator reads this script and uploads it into the library of Microsoft
# Defender for Endpoint; weapon runs it by its name with three arguments and nothing else:
#
#   weapon-end-process.ps1 NUMBER STARTED SHA256
#
# The number of a process is given out again. So the time of its start and the hash of its program are compared here, on
# the device, right before the end. The last line of the output is the answer: ended, gone, another,
# refused, or unseen when the end was asked for and did not show in time.
param(
    [Parameter(Mandatory = $true, Position = 0)][int]$Number,
    [Parameter(Mandatory = $true, Position = 1)][string]$Started,
    [Parameter(Mandatory = $true, Position = 2)][string]$Sha256
)

$ErrorActionPreference = 'Stop'

function Answer([string]$Word, [int]$Code) {
    Write-Output ('{"weapon":"' + $Word + '"}')
    exit $Code
}

# The start stays a text: PowerShell would read a time in the language of the device.
$culture = [System.Globalization.CultureInfo]::InvariantCulture
$wanted = [System.DateTimeOffset]::Parse($Started, $culture).UtcDateTime

try { $process = Get-Process -Id $Number } catch { Answer 'gone' 3 }

try {
    # While this handle is open, Windows gives the number to nobody else.
    if ($null -eq $process.Handle) { throw 'no handle' }
    $apart = [Math]::Abs(($process.StartTime.ToUniversalTime() - $wanted).TotalMilliseconds)
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $process.Path).Hash
} catch {
    if ($process.HasExited) { Answer 'gone' 3 }
    Answer 'refused' 3
}

if ($apart -ge 1 -or $hash -ne $Sha256) { Answer 'another' 3 }

try {
    # Stop-Process would also stop the services that depend on one.
    $process.Kill()
} catch {
    if ($process.HasExited) { Answer 'gone' 3 }
    Answer 'refused' 3
}

# The end was asked for. Whoever does not see it may not say that nothing happened.
try { $ended = $process.WaitForExit(10000) } catch { $ended = $false }
if ($ended) { Answer 'ended' 0 }
Answer 'unseen' 4
