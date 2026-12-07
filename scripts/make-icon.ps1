Add-Type -AssemblyName System.Drawing

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size)
$graphics = [System.Drawing.Graphics]::FromImage($bmp)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit

$background = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 11, 15, 23))
$accent = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 245, 158, 11))
$ink = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 11, 15, 23))

$graphics.FillRectangle($background, 0, 0, $size, $size)
$graphics.FillRectangle($accent, 176, 176, 672, 672)

$font = New-Object System.Drawing.Font('Segoe UI', 430, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$format = New-Object System.Drawing.StringFormat
$format.Alignment = [System.Drawing.StringAlignment]::Center
$format.LineAlignment = [System.Drawing.StringAlignment]::Center
$rect = New-Object System.Drawing.RectangleF(0, 10, $size, $size)
$graphics.DrawString('F', $font, $ink, $rect, $format)

$out = Join-Path $PSScriptRoot '..\apps\desktop\app-icon.png'
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)

$font.Dispose()
$background.Dispose()
$accent.Dispose()
$ink.Dispose()
$graphics.Dispose()
$bmp.Dispose()

Write-Output $out
