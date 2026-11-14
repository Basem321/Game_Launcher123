# Draws the Radial Launcher app icon with GDI+ and packs it into a real .ico
# (classic uncompressed BMP entries: 16/32/48/64/256).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function Resolve-IconOut {
    $p = Join-Path $PSScriptRoot '..\assets\app.ico'
    $full = [System.IO.Path]::GetFullPath($p)
    New-Item -ItemType Directory -Force -Path (Split-Path $full) | Out-Null
    return $full
}

function New-Png([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)

    $bg     = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 20, 22, 28))
    $accent = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 255, 122, 46))
    $ring   = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(200, 24, 26, 33))

    # background disc
    $g.FillEllipse($bg, [float]($size * 0.03), [float]($size * 0.03), [float]($size * 0.94), [float]($size * 0.94))

    # four wheel slices with gaps (emote-wheel look)
    for ($i = 0; $i -lt 4; $i++) {
        $start = 90 + $i * 90 + 5
        $g.FillPie($accent,
            [float]($size * 0.13), [float]($size * 0.13),
            [float]($size * 0.74), [float]($size * 0.74),
            [float]$start, [float]80)
    }

    # center circle + dot
    $g.FillEllipse($ring,   [float]($size * 0.38), [float]($size * 0.38), [float]($size * 0.24), [float]($size * 0.24))
    $g.FillEllipse($accent, [float]($size * 0.45), [float]($size * 0.45), [float]($size * 0.10), [float]($size * 0.10))

    $g.Dispose()
    return $bmp
}

# Encode a bitmap as a classic ICO entry: BITMAPINFOHEADER + BGRA pixels (bottom-up) + AND mask
function Get-IcoEntry([System.Drawing.Bitmap]$bmp) {
    $size = $bmp.Width
    $maskRowBytes = [Math]::Ceiling($size / 8.0)
    $maskRowBytes = [int]([Math]::Ceiling($maskRowBytes / 4.0) * 4)
    $pixelBytes = $size * $size * 4
    $total = 40 + $pixelBytes + $maskRowBytes * $size

    $data = New-Object byte[] $total
    [BitConverter]::GetBytes(40).CopyTo($data, 0)                    # biSize
    [BitConverter]::GetBytes([int]$size).CopyTo($data, 4)            # width
    [BitConverter]::GetBytes([int]($size * 2)).CopyTo($data, 8)      # height (XOR + AND)
    [BitConverter]::GetBytes([uint16]1).CopyTo($data, 12)            # planes
    [BitConverter]::GetBytes([uint16]32).CopyTo($data, 14)           # bpp
    [BitConverter]::GetBytes([int]0).CopyTo($data, 16)               # compression
    [BitConverter]::GetBytes([int]$pixelBytes).CopyTo($data, 20)     # image size

    $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
    $bd = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly,
        [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {
        $pixels = New-Object byte[] $pixelBytes
        [System.Runtime.InteropServices.Marshal]::Copy($bd.Scan0, $pixels, 0, $pixelBytes)
        for ($y = 0; $y -lt $size; $y++) {
            $srcRow = ($size - 1 - $y) * $size * 4
            [Array]::Copy($pixels, $srcRow, $data, 40 + $y * $size * 4, $size * 4)
        }
    } finally {
        $bmp.UnlockBits($bd)
    }
    # AND mask stays all-zero: 0 = opaque, alpha channel decides
    return $data
}

$sizes = @(16, 32, 48, 64, 256)
$entries = @{}
foreach ($s in $sizes) {
    $bmp = New-Png $s
    $entries[$s] = Get-IcoEntry $bmp
    $bmp.Dispose()
}

$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
$bw.Write([uint16]0)
$bw.Write([uint16]1)
$bw.Write([uint16]$sizes.Count)

$offset = 6 + 16 * $sizes.Count
foreach ($s in $sizes) {
    $bytes = $entries[$s]
    $b = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([byte]$b)
    $bw.Write([byte]$b)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$bytes.Length)
    $bw.Write([uint32]$offset)
    $offset += $bytes.Length
}
foreach ($s in $sizes) { $bw.BaseStream.Write($entries[$s], 0, $entries[$s].Length) }
$bw.Flush()

$outFile = Resolve-IconOut
[System.IO.File]::WriteAllBytes($outFile, $ms.ToArray())
$bw.Dispose(); $ms.Dispose()
Write-Host "Icon written: $outFile"
