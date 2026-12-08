[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Identity,

    [string]$Issuer = "https://token.actions.githubusercontent.com",

    [string]$Directory = ".",

    [string]$Cosign = "cosign"
)

$ErrorActionPreference = "Stop"

if (-not (Get-Command $Cosign -ErrorAction SilentlyContinue)) {
    throw "cosign is not installed. See https://docs.sigstore.dev/cosign/system_config/installation/"
}

$releaseDirectory = (Resolve-Path -LiteralPath $Directory).Path
$manifest = Join-Path $releaseDirectory "SHA256SUMS"
$bundle = Join-Path $releaseDirectory "SHA256SUMS.sigstore.json"

if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
    throw "Missing $manifest"
}
if (-not (Test-Path -LiteralPath $bundle -PathType Leaf)) {
    throw "Missing $bundle"
}

Write-Host "Verifying Sigstore signature for identity:"
Write-Host "  $Identity"

& $Cosign verify-blob $manifest `
    --bundle $bundle `
    --certificate-identity $Identity `
    --certificate-oidc-issuer $Issuer

if ($LASTEXITCODE -ne 0) {
    throw "Sigstore signature verification failed."
}

Write-Host "Signature valid. Verifying SHA-256 hashes..."

$mismatches = 0
$checked = 0
foreach ($line in Get-Content -LiteralPath $manifest) {
    if ([string]::IsNullOrWhiteSpace($line)) {
        continue
    }

    if ($line -notmatch '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
        throw "Invalid SHA256SUMS line: $line"
    }

    $expected = $Matches[1].ToLowerInvariant()
    $relative = $Matches[2].Trim()
    $file = Join-Path $releaseDirectory $relative

    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
        Write-Host "ERROR: missing file: $relative" -ForegroundColor Red
        $mismatches++
        continue
    }

    $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    $checked++

    if ($actual -ne $expected) {
        Write-Host "ERROR: SHA-256 mismatch: $relative" -ForegroundColor Red
        Write-Host "  expected: $expected" -ForegroundColor Red
        Write-Host "  actual:   $actual" -ForegroundColor Red
        $mismatches++
    } else {
        Write-Host "OK: $relative"
    }
}

if ($checked -eq 0) {
    throw "SHA256SUMS contains no verifiable entries."
}
if ($mismatches -ne 0) {
    throw "$mismatches artifact(s) failed verification."
}

Write-Host "Release verified: $checked artifact(s), signature valid, all hashes match."
