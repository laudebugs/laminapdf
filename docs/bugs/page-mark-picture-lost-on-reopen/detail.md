# A picture watermark's picture was lost when the file was reopened

[Resolution](resolution.md).

## What we saw

Add a picture watermark in Page marks, save, open the file again and choose Edit in Manage page marks. The dialog showed no picture and asked for one again, though the file still drew the watermark. Updating the mark without choosing a picture was refused.

## Cause

A mark keeps what it was made from as JSON in its page piece, and the JSON names a picture only by the hash of its bytes (a blob ID). The bytes themselves live in the session's blob store, which a reopened file starts without. The picture on the page is an image XObject the core decoded, so the file held no copy the dialog could show or hand back to the core.

## How to reproduce

`laminapdf-ops`' `a_picture_watermark_gives_its_file_back_after_a_save_and_reopen` adds a picture watermark, saves, reopens and asks for the picture.
