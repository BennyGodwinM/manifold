# Checks the guide site in docs/: every page is well-formed, has a title, a
# description and the shared navigation, every local link and image exists, no
# page or style sheet loads anything from outside, no VERIFY-UI marker is left,
# and text colours keep a
# contrast of at least 7:1 in both themes. Exits 1 on any failure.
$ErrorActionPreference = "Stop"
$docs = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot "..\docs"))
$failures = New-Object System.Collections.Generic.List[string]
function Add-Failure($where, $what) { $failures.Add("${where}: $what") }

$pages = @(Get-ChildItem $docs -Recurse -Filter *.html)
if (-not $pages) { Add-Failure "docs" "no pages" }

$parsed = @{}
foreach ($page in $pages) {
    $name = $page.FullName.Substring($docs.Length + 1)
    try {
        $settings = New-Object Xml.XmlReaderSettings
        $settings.DtdProcessing = [Xml.DtdProcessing]::Ignore
        $settings.XmlResolver = $null
        $reader = [Xml.XmlReader]::Create($page.FullName, $settings)
        try {
            $xml = New-Object Xml.XmlDocument
            $xml.XmlResolver = $null
            $xml.Load($reader)
        }
        finally { $reader.Close() }
        $parsed[$page.FullName] = $xml
    }
    catch { Add-Failure $name "not well-formed: $($_.Exception.InnerException.Message)$($_.Exception.Message)" }
}

function Get-Nodes($xml, $xpath) { @($xml.SelectNodes($xpath)) }
function Resolve-Local($from, $reference) {
    $path = ($reference -split '#')[0]
    if (-not $path) { return $from }
    [IO.Path]::GetFullPath((Join-Path (Split-Path $from) $path))
}

$links = 0
$navigation = $null
foreach ($page in $pages) {
    $xml = $parsed[$page.FullName]
    if (-not $xml) { continue }
    $name = $page.FullName.Substring($docs.Length + 1)

    $title = @(Get-Nodes $xml "//*[local-name()='head']/*[local-name()='title']")
    if (-not $title -or -not $title[0].InnerText.Trim()) { Add-Failure $name "no title" }
    $description = @(Get-Nodes $xml "//*[local-name()='meta'][@name='description']")
    if (-not $description -or -not $description[0].content.Trim()) { Add-Failure $name "no description" }

    $nav = @(Get-Nodes $xml "//*[local-name()='nav'][@id='site-nav']//*[local-name()='a']")
    if (-not $nav) { Add-Failure $name "no shared navigation" }
    else {
        $targets = ($nav | ForEach-Object { Resolve-Local $page.FullName $_.href }) -join '|'
        if ($null -eq $navigation) { $navigation = $targets }
        elseif ($targets -ne $navigation) { Add-Failure $name "navigation differs from other pages" }
    }

    foreach ($element in (Get-Nodes $xml "//*[@href or @src]")) {
        $tag = $element.LocalName
        if ($tag -eq "base") { continue } # the 404 page's address on GitHub Pages
        foreach ($attribute in "href", "src") {
            $value = $element.GetAttribute($attribute)
            if (-not $value) { continue }
            if ($value -match '^(?i)(https?:|//|mailto:|data:)') {
                if ($tag -ne "a") { Add-Failure $name "external resource on <$tag>: $value" }
                continue
            }
            $links++
            $target = Resolve-Local $page.FullName $value
            if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
                Add-Failure $name "broken link: $value"
                continue
            }
            $anchor = ($value -split '#', 2)[1]
            if ($anchor -and $parsed[$target] -and
                -not (Get-Nodes $parsed[$target] "//*[@id='$anchor']")) {
                Add-Failure $name "missing anchor: $value"
            }
        }
    }
    foreach ($image in (Get-Nodes $xml "//*[local-name()='img']")) {
        if (-not $image.HasAttribute("alt") -or ($image.ParentNode.LocalName -eq "figure" -and -not $image.alt)) { Add-Failure $name "image without alt text: $($image.src)" }
    }
    foreach ($style in (Get-Nodes $xml "//*[local-name()='style'] | //@style")) {
        $css = if ($style -is [Xml.XmlAttribute]) { $style.Value } else { $style.InnerText }
        if ($css -match '(?i)@import|@font-face|url\(\s*["'']?(https?:|//)') {
            Add-Failure $name "external resource in inline style"
        }
    }
}

$cssFile = Join-Path $docs "assets\site.css"
$css = Get-Content $cssFile -Raw
if ($css -match '(?i)@import|@font-face|url\(\s*["'']?(https?:|//)') {
    Add-Failure "assets\site.css" "external resource"
}

# WCAG relative luminance and contrast, from the colour variables.
function Get-Variables($selector) {
    $found = @{}
    $block = [regex]::Match($css, "(?ms)^$selector\s*\{(.*?)\}")
    foreach ($m in [regex]::Matches($block.Groups[1].Value, '--([\w-]+)\s*:\s*#([0-9a-fA-F]{6})')) {
        $found[$m.Groups[1].Value] = $m.Groups[2].Value
    }
    $found
}
function Get-Luminance($hex) {
    $sum = 0.0
    $weights = 0.2126, 0.7152, 0.0722
    for ($i = 0; $i -lt 3; $i++) {
        $c = [Convert]::ToInt32($hex.Substring(2 * $i, 2), 16) / 255.0
        $c = if ($c -le 0.03928) { $c / 12.92 } else { [Math]::Pow(($c + 0.055) / 1.055, 2.4) }
        $sum += $weights[$i] * $c
    }
    $sum
}
$themes = @{
    dark  = Get-Variables ':root'
    light = Get-Variables ':root\[data-theme="light"\]'
}
foreach ($theme in "dark", "light") {
    $colours = $themes[$theme]
    $lowest = 100.0
    $pair = ""
    foreach ($ink in "text", "muted", "link", "ok", "warn", "bad") {
        foreach ($ground in "bg", "panel", "raised") {
            if (-not $colours[$ink] -or -not $colours[$ground]) {
                Add-Failure "assets\site.css" "$theme theme lacks --$ink or --$ground"
                continue
            }
            $a = Get-Luminance $colours[$ink]
            $b = Get-Luminance $colours[$ground]
            $ratio = ([Math]::Max($a, $b) + 0.05) / ([Math]::Min($a, $b) + 0.05)
            if ($ratio -lt $lowest) { $lowest = $ratio; $pair = "--$ink on --$ground" }
            if ($ratio -lt 7.0) {
                Add-Failure "assets\site.css" ("{0}: --{1} on --{2} is {3:N2}:1" -f $theme, $ink, $ground, $ratio)
            }
        }
    }
    $body = (Get-Luminance $colours["text"]), (Get-Luminance $colours["bg"]) | Sort-Object
    Write-Host ("contrast, {0}: body text {1:N1}:1, lowest {2:N2}:1 ({3})" -f `
            $theme, (($body[1] + 0.05) / ($body[0] + 0.05)), $lowest, $pair)
}

$unverified = @($pages | Select-String -SimpleMatch "VERIFY-UI")
foreach ($marker in $unverified) {
    Add-Failure $marker.Path.Substring($docs.Length + 1) "VERIFY-UI marker on line $($marker.LineNumber)"
}
Write-Host "pages: $($pages.Count), local links and images checked: $links, VERIFY-UI markers: $($unverified.Count)"
if ($failures.Count) {
    $failures | ForEach-Object { Write-Host "FAIL $_" }
    Write-Host "site check failed: $($failures.Count) problem(s)"
    exit 1
}
Write-Host "site check passed"
exit 0
