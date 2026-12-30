# Generates bykyo-branded 24-bit BMP wizard images for Inno Setup 6.
# Output:
#   installer/wizard-sidebar.bmp (164x314, 24-bit uncompressed BMP)
#   installer/wizard-small.bmp   (55x58,   24-bit uncompressed BMP)
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Drawing

$installerDir = $PSScriptRoot
$rootDir      = Split-Path $installerDir -Parent
$icoPath      = Join-Path $rootDir 'crates\vcontrol-ui\assets\vcontrol.ico'

if (-not (Test-Path $icoPath)) {
    throw "Official icon not found: $icoPath"
}

function Get-LargestPngFromIco {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $count = [BitConverter]::ToUInt16($bytes, 4)
    $bestSize = 0
    $bestOffset = 0
    $bestLen = 0
    for ($i = 0; $i -lt $count; $i++) {
        $off = 6 + ($i * 16)
        $w = $bytes[$off]
        if ($w -eq 0) { $w = 256 }
        $len  = [BitConverter]::ToUInt32($bytes, $off + 8)
        $ioff = [BitConverter]::ToUInt32($bytes, $off + 12)
        if ($bytes[$ioff] -eq 0x89 -and $bytes[$ioff + 1] -eq 0x50 -and $w -ge $bestSize) {
            $bestSize   = $w
            $bestOffset = $ioff
            $bestLen    = $len
        }
    }
    if ($bestLen -eq 0) {
        throw "No embedded PNG frame found in $Path"
    }
    $pngBytes = New-Object byte[] $bestLen
    [Array]::Copy($bytes, $bestOffset, $pngBytes, 0, $bestLen)
    $ms = New-Object System.IO.MemoryStream(, $pngBytes)
    $img = [System.Drawing.Image]::FromStream($ms)
    # Clone into an independent Bitmap so we can dispose the stream safely.
    $bmp = New-Object System.Drawing.Bitmap($img.Width, $img.Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.DrawImage($img, 0, 0, $img.Width, $img.Height)
    $g.Dispose()
    $img.Dispose()
    $ms.Dispose()
    return $bmp
}

# bykyo brand palette
$bgDark     = [System.Drawing.Color]::FromArgb(0x0D, 0x0D, 0x0F)
$bgPanel    = [System.Drawing.Color]::FromArgb(0x16, 0x16, 0x1B)
$fgWhite    = [System.Drawing.Color]::FromArgb(0xF5, 0xF5, 0xF7)
$fgMuted    = [System.Drawing.Color]::FromArgb(0x9A, 0x9A, 0xA6)
$accentGold = [System.Drawing.Color]::FromArgb(0xFF, 0xDD, 0x00)
$lineSubtle = [System.Drawing.Color]::FromArgb(0x26, 0x26, 0x2E)

$logo = Get-LargestPngFromIco -Path $icoPath

try {
    # ------------------------------------------------------------------
    # 1. wizard-sidebar.bmp (164 x 314, 24-bit RGB BMP)
    # ------------------------------------------------------------------
    $sideW = 164
    $sideH = 314
    $sideBmp = New-Object System.Drawing.Bitmap($sideW, $sideH, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($sideBmp)
    try {
        $g.SmoothingMode      = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.InterpolationMode  = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode    = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.TextRenderingHint  = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit

        # Dark canvas with subtle top-to-bottom depth
        $bgRect = New-Object System.Drawing.Rectangle(0, 0, $sideW, $sideH)
        $grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
            $bgRect,
            $bgDark,
            $bgPanel,
            [System.Drawing.Drawing2D.LinearGradientMode]::Vertical
        )
        $g.FillRectangle($grad, $bgRect)
        $grad.Dispose()

        # Left vertical bykyo accent stripe (3px)
        $accentBrush = New-Object System.Drawing.SolidBrush($accentGold)
        $g.FillRectangle($accentBrush, 0, 0, 3, $sideH)

        # Right subtle hairline divider
        $hairPen = New-Object System.Drawing.Pen($lineSubtle, 1)
        $g.DrawLine($hairPen, $sideW - 1, 0, $sideW - 1, $sideH)
        $hairPen.Dispose()

        # Official V-Control logo (76x76, centered horizontally)
        $logoSize = 76
        $logoX = [int](($sideW - $logoSize) / 2)
        $logoY = 52
        $g.DrawImage($logo, $logoX, $logoY, $logoSize, $logoSize)

        # Brand title: "V-Control" (#F5F5F7) + "." (#FFDD00)
        $titleFont = New-Object System.Drawing.Font('Segoe UI', 14.5, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Point)
        $whiteBrush = New-Object System.Drawing.SolidBrush($fgWhite)
        $sf = [System.Drawing.StringFormat]::GenericTypographic
        $mainSize = $g.MeasureString('V-Control', $titleFont, 1000, $sf)
        $dotSize  = $g.MeasureString('.', $titleFont, 1000, $sf)
        $totalW   = $mainSize.Width + $dotSize.Width
        $titleX   = ($sideW - $totalW) / 2.0
        $titleY   = 144.0
        $g.DrawString('V-Control', $titleFont, $whiteBrush, [float]$titleX, [float]$titleY, $sf)
        $g.DrawString('.', $titleFont, $accentBrush, [float]($titleX + $mainSize.Width), [float]$titleY, $sf)

        # Short yellow accent rule below title
        $ruleW = 36
        $ruleX = [int](($sideW - $ruleW) / 2)
        $g.FillRectangle($accentBrush, $ruleX, 178, $ruleW, 2)

        # Subtitle: "HP Victus & OMEN"
        $subFont = New-Object System.Drawing.Font('Segoe UI', 8.5, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Point)
        $mutedBrush = New-Object System.Drawing.SolidBrush($fgMuted)
        $subText = 'HP Victus & OMEN'
        $subSize = $g.MeasureString($subText, $subFont, 1000, $sf)
        $subX = ($sideW - $subSize.Width) / 2.0
        $g.DrawString($subText, $subFont, $mutedBrush, [float]$subX, 192.0, $sf)

        # Footer: "bykyo"
        $footFont = New-Object System.Drawing.Font('Segoe UI', 8.5, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Point)
        $footText = 'bykyo'
        $footSize = $g.MeasureString($footText, $footFont, 1000, $sf)
        $footX = ($sideW - $footSize.Width) / 2.0
        $g.DrawString($footText, $footFont, $accentBrush, [float]$footX, 282.0, $sf)

        $titleFont.Dispose()
        $subFont.Dispose()
        $footFont.Dispose()
        $whiteBrush.Dispose()
        $mutedBrush.Dispose()
        $accentBrush.Dispose()
    } finally {
        $g.Dispose()
    }

    $sideOut = Join-Path $installerDir 'wizard-sidebar.bmp'
    $sideBmp.Save($sideOut, [System.Drawing.Imaging.ImageFormat]::Bmp)
    $sideBmp.Dispose()

    # ------------------------------------------------------------------
    # 2. wizard-small.bmp (55 x 58, 24-bit RGB BMP)
    # ------------------------------------------------------------------
    $smallW = 55
    $smallH = 58
    $smallBmp = New-Object System.Drawing.Bitmap($smallW, $smallH, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g2 = [System.Drawing.Graphics]::FromImage($smallBmp)
    try {
        $g2.SmoothingMode     = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g2.PixelOffsetMode   = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

        $g2.Clear($bgDark)

        # Bottom bykyo accent bar (2px)
        $accentBrush2 = New-Object System.Drawing.SolidBrush($accentGold)
        $g2.FillRectangle($accentBrush2, 0, $smallH - 2, $smallW, 2)
        $accentBrush2.Dispose()

        # Crisp centered official logo (40x40)
        $sLogo = 40
        $sX = [int](($smallW - $sLogo) / 2)
        $sY = [int](($smallH - 2 - $sLogo) / 2)
        $g2.DrawImage($logo, $sX, $sY, $sLogo, $sLogo)
    } finally {
        $g2.Dispose()
    }

    $smallOut = Join-Path $installerDir 'wizard-small.bmp'
    $smallBmp.Save($smallOut, [System.Drawing.Imaging.ImageFormat]::Bmp)
    $smallBmp.Dispose()

    # Verify generated BMP dimensions and pixel format
    foreach ($p in @($sideOut, $smallOut)) {
        $check = [System.Drawing.Image]::FromFile($p)
        $info = "$(Split-Path $p -Leaf): $($check.Width)x$($check.Height) $($check.PixelFormat) ($((Get-Item $p).Length) bytes)"
        $check.Dispose()
        Write-Host $info
    }
} finally {
    $logo.Dispose()
}
