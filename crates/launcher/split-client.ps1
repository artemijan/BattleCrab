# Cuts client.7z into CDN-cacheable parts plus the manifest.json the launcher reads.
# Upload the whole output folder as `client/` next to where client.7z used to live.
#
#   pwsh crates/launcher/split-client.ps1 -Source D:/client.7z -OutDir D:/client
#
# Re-uploading a new client under the same part names? Purge the CDN cache for
# client/*, or players can get a fresh manifest with stale parts (the 7z CRCs would
# then fail the install rather than corrupt it).
param(
    [string]$Source = 'D:\client.7z',
    [string]$OutDir = 'D:\client',
    # Decimal 500 MB: comfortably under Cloudflare's 512 MB per-file cache limit
    # whether that limit is read as MB or MiB.
    [long]$PartSize = 500000000
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$name = [IO.Path]::GetFileName($Source)
$in = [IO.File]::OpenRead($Source)
$total = $in.Length
$buf = New-Object byte[] (8MB)
$parts = @()
$i = 0
try {
    while ($in.Position -lt $total) {
        $i++
        $partName = '{0}.{1:D3}' -f $name, $i
        $out = [IO.File]::Create((Join-Path $OutDir $partName))
        $written = [long]0
        try {
            while ($written -lt $PartSize) {
                $want = [int][Math]::Min($buf.Length, $PartSize - $written)
                $n = $in.Read($buf, 0, $want)
                if ($n -le 0) { break }
                $out.Write($buf, 0, $n)
                $written += $n
            }
        } finally { $out.Close() }
        $parts += [ordered]@{ name = $partName; size = $written }
        Write-Host "$partName $written"
    }
} finally { $in.Close() }

$manifest = [ordered]@{ archive = $name; size = $total; parts = $parts }
$manifest | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8NoBOM (Join-Path $OutDir 'manifest.json')
$sum = ($parts | ForEach-Object { $_.size } | Measure-Object -Sum).Sum
if ($sum -ne $total) { throw "size mismatch: $sum vs $total" }
Write-Host "done: $i parts, $total bytes"
