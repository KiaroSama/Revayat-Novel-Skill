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

## Batch scanning

```sh
revayat-novel clean-scan batch scans --mode survey --json
revayat-novel clean-scan batch a.png b.jpg --mode preview --out review --threshold 244
revayat-novel --device gpu clean-scan batch scans --mode run --out cleaned --json
```

Pass one or more files or folders. Each folder expands in filename order at its
position in the list. Use zero-padded page names for numeric order. The command
reads immediate PNG, JPEG (.jpg and .jpeg), GIF, WebP, TIFF (.tif and .tiff)
and BMP files. It skips subfolders and unrelated files. An empty selection fails.
The selected device is initialized once for the invocation. CPU remains the default.

Survey makes no image files and rejects `--out`, `--threshold` and `--force`.
Run (the default) and preview need a new `--out` directory and use the same
threshold and color protections as a single page. Run writes `000001.png`.
Preview writes `000001/original.png` and `000001/cleaned.png`. Numbering starts
at 1 and keeps the position of a failed page vacant. Use a fresh directory for retries.

With `--json`, read `mode`, `succeeded`, `failed` and the ordered `items` list.
Each item gives its `index`, `input`, `outputs`, `survey` (for survey and run)
and `error`. A failed page has no outputs and a non-null error. The command
continues after page errors and returns 1 if any failed. A bad invocation,
unreadable directory or output setup failure can stop the batch before processing.
Keep the report private because it contains local file paths.
