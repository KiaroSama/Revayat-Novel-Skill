# Watermarks on a scan

A watermark in a page raster shares pixels with text and illustrations.
Keep the original page alongside every cleaned derivative. For a PDF source,
use a separately rendered or extracted page image for the cleaning commands.

## Survey, preview and clean

```sh
revayat-novel clean-scan survey "page.png" --json
revayat-novel clean-scan preview "page.png" --out "preview" --threshold 244
revayat-novel clean-scan run "page.png" --out "page-cleaned.png" --threshold 244
```

Survey reports the raster dimensions and colored-pixel fraction. Preview writes
`original.png` and `cleaned.png` into a separate directory. Open both before
choosing the settings for `run`, which writes a separate PNG file.

Cleanup normally stops above 6% colored pixels to protect color artwork.
`--force` bypasses that limit. When cleanup runs, it whitens colored pixels
and can also whiten pale grayscale pixels at or above the brightness threshold.
The default threshold during cleanup is 244. A fully gray raster needs an
explicit `--threshold` to activate cleanup. Compare faint strokes, halftones
and fine image details before using the derivative.

## Use the cleaned page for review

Compare the cleaned page against the original while reading or testing OCR.
Keep the original PDF and its review evidence together. A cleaned PNG has
different bytes and cannot supply source-bound OCR coverage for the PDF.
Preserve original illustration bytes and dimensions where the source supplies
separate assets. Record any raster derivative and its intended use.
