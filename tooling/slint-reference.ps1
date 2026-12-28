param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$repo = 'acrawford0000/osu-toolbox'
function Read-ReleaseList {
    $json = gh api "repos/$repo/releases?per_page=100"
    if ($LASTEXITCODE) { throw 'Cannot list published releases' }
    $json | ConvertFrom-Json | ForEach-Object { $_ } |
        Where-Object { !$_.draft -and $_.published_at -and $_.assets.name -match 'windows-x64-portable.zip$' } |
        Sort-Object published_at -Descending | Select-Object -First 1
}
$release = Read-ReleaseList
$tag = $release.tag_name
if ($tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Unexpected tag' }
$dir = Join-Path $Destination "$tag-$([guid]::NewGuid())"
New-Item -ItemType Directory -Path $dir | Out-Null
$base = "osu-toolbox-$($tag.Substring(1))-windows-x64"
$assets = @("SHA256SUMS.txt","$base-portable.zip","$base-setup.exe")
foreach ($name in $assets) {
    $asset = $release.assets | Where-Object name -eq $name
    if (!$asset -or $asset.browser_download_url -cne "https://github.com/$repo/releases/download/$tag/$name") { throw "Unexpected asset $name" }
    gh release download $tag -R $repo -p $name -D $dir
    if ($LASTEXITCODE) { throw "Could not download $name" }
    $hash = (Get-FileHash (Join-Path $dir $name)).Hash.ToLowerInvariant()
    if ($asset.digest -cne "sha256:$hash") { throw "Digest mismatch for $name" }
    if ($name -ne 'SHA256SUMS.txt' -and !(Select-String -LiteralPath (Join-Path $dir 'SHA256SUMS.txt') -Pattern "^$hash\s+\*?$([regex]::Escape($name))$")) { throw "Missing checksum for $name" }
}
git fetch "https://github.com/$repo.git" "refs/tags/$tag"
if ($LASTEXITCODE) { throw 'Cannot resolve tag' }
$revision = git rev-parse 'FETCH_HEAD^{commit}'
if ($LASTEXITCODE) { throw 'Missing commit' }
Expand-Archive (Join-Path $dir "$base-portable.zip") (Join-Path $dir portable)
$files = Get-ChildItem $dir -Recurse -Filter *.exe | ForEach-Object {
    [ordered]@{name=$_.Name;version=$_.VersionInfo.ProductVersion;sha256=(Get-FileHash $_).Hash;signature=(Get-AuthenticodeSignature $_).Status.ToString()}
}
if ($files.Count -lt 2) { throw 'Missing portable EXE' }
[ordered]@{tag=$tag;published=$release.published_at;revision=$revision;os=[Environment]::OSVersion.VersionString;gpu=@(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,CurrentRefreshRate);assets=@($release.assets | Where-Object name -in $assets | Select-Object browser_download_url,digest);files=$files} | ConvertTo-Json -Depth 5 | Tee-Object (Join-Path $dir pin.json)
