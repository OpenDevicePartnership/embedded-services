<#
.SYNOPSIS
Runs Waratah on a .wara file and extracts its HID report descriptor into a file containing a fragment of
Rust code - specifically an array declaration suitable for usage in a include!() invocation
e.g. let REPORT_DESCRIPTOR: &[u8] = include!("hid/FanReportDescriptor.rs");
.EXAMPLE
.\Extract-HidReportDescriptor.ps1 -WaraPath .\FanReportDescriptor.wara
Rust: const REPORT_DESCRIPTOR: &[u8] = include!("hid/FanReportDescriptor.rs");
.EXAMPLE
.\Extract-HidReportDescriptor.ps1 -WaraPath .\Fan.wara -WaratahPath 'C:\hid\Waratah-Published\WaratahCmd.exe'
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string] $WaraPath,
    [string] $WaratahPath = 'WaratahCmd.exe',
    [string] $OutputPath,
    [switch] $NoCleanup
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$inputFile = (Resolve-Path -LiteralPath $WaraPath).ProviderPath
$HeaderPath = [System.IO.Path]::ChangeExtension($inputFile, '.h')
if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $OutputPath = [System.IO.Path]::ChangeExtension($inputFile, '.rs')
}
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath)
foreach ($sourcePath in @($inputFile, $HeaderPath)) {
    if ([string]::Equals($sourcePath, $output, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'OutputPath must not overwrite the .wara file or generated header.'
    }
}

$waratah = Get-Command -Name $WaratahPath -CommandType Application -ErrorAction Stop
Push-Location -LiteralPath (Split-Path -Parent $inputFile)
try {
    & $waratah.Path -s $inputFile
    if ($LASTEXITCODE -ne 0) {
        throw "Waratah failed with exit code $LASTEXITCODE."
    }
}
finally {
    Pop-Location
}

$header = Get-Content -LiteralPath $HeaderPath -Raw
$declaration = [regex]::Match(
    $header,
    'static\s+const\s+uint8_t\s+hidReportDescriptor\s*\[\s*\]\s*=\s*\{(?<bytes>.*?)\}\s*;',
    [System.Text.RegularExpressions.RegexOptions]::Singleline
)
if (-not $declaration.Success) {
    throw "Could not find the hidReportDescriptor array in '$HeaderPath'."
}

$sourceInitializer = $declaration.Groups['bytes'].Value

[System.IO.File]::WriteAllText($output, '&[' + $sourceInitializer + ']', [System.Text.UTF8Encoding]::new($false))
Write-Output "Wrote report descriptor to '$output'."

if (-not $NoCleanup) {
    Remove-Item -LiteralPath $HeaderPath
}
