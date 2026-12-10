# Generates PNG and Windows ICO assets for Yomu
$assetsDir = Join-Path $PSScriptRoot "..\assets"
New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

$masterIcon = Join-Path $assetsDir "icon-1024.png"
$pngPath = Join-Path $assetsDir "icon.png"
$icoPath = Join-Path $assetsDir "icon.ico"

$hasMagick = (Get-Command magick -ErrorAction SilentlyContinue) -ne $null
if ((Test-Path $masterIcon) -and $hasMagick) {
    Write-Host "Generating icon.png and icon.ico from icon-1024.png using ImageMagick..."
    & magick $masterIcon -resize 256x256 $pngPath
    & magick $masterIcon -define icon:auto-resize=256,128,64,48,32,16 $icoPath
    Write-Host "Assets generated successfully in $assetsDir"
    exit 0
}

# Fallback: Procedural generation via System.Drawing
Add-Type -AssemblyName System.Drawing

$width = 256
$height = 256
$bmp = New-Object System.Drawing.Bitmap($width, $height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

$g.Clear([System.Drawing.Color]::Transparent)

# Outer squircle (#2FE50B)
$rect = New-Object System.Drawing.Rectangle(12, 12, 232, 232)
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$radius = 54
$d = $radius * 2
$path.AddArc($rect.X, $rect.Y, $d, $d, 180, 90)
$path.AddArc($rect.Right - $d, $rect.Y, $d, $d, 270, 90)
$path.AddArc($rect.Right - $d, $rect.Bottom - $d, $d, $d, 0, 90)
$path.AddArc($rect.X, $rect.Bottom - $d, $d, $d, 90, 90)
$path.CloseFigure()

$bgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 47, 229, 11))
$g.FillPath($bgBrush, $path)

# Centered 'D' in pure black
$fgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 9, 9, 11))
$font = New-Object System.Drawing.Font("Arial Black", 120, [System.Drawing.FontStyle]::Bold)
$sf = New-Object System.Drawing.StringFormat
$sf.Alignment = [System.Drawing.StringAlignment]::Center
$sf.LineAlignment = [System.Drawing.StringAlignment]::Center
$g.DrawString("D", $font, $fgBrush, (New-Object System.Drawing.RectangleF(0, 0, 256, 256)), $sf)

$bmp.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)

# Build .ico with PNG payload
$pngBytes = [System.IO.File]::ReadAllBytes($pngPath)
$icoStream = New-Object System.IO.MemoryStream
$writer = New-Object System.IO.BinaryWriter($icoStream)

$writer.Write([uint16]0) # Reserved
$writer.Write([uint16]1) # Type (1=icon)
$writer.Write([uint16]1) # Count (1 image)

$writer.Write([byte]0)   # Width (0 = 256px)
$writer.Write([byte]0)   # Height (0 = 256px)
$writer.Write([byte]0)   # Color count
$writer.Write([byte]0)   # Reserved
$writer.Write([uint16]1) # Planes
$writer.Write([uint16]32)# Bit count
$writer.Write([uint32]$pngBytes.Length)
$writer.Write([uint32]22) # Image offset (6 + 16 = 22)

$writer.Write($pngBytes)
$writer.Flush()

[System.IO.File]::WriteAllBytes($icoPath, $icoStream.ToArray())

$writer.Dispose()
$icoStream.Dispose()
$g.Dispose()
$bmp.Dispose()

Write-Host "Icons generated in $assetsDir"
