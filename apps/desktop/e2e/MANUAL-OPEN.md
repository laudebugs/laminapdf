# Opening from the OS and its recent lists: manual checks

The e2e runs cover a second launch with a path and a cold start with a path, the app's own recent list and reloading a changed file, on all three OSes. Check by hand, once per OS with a dev bundle, what WebDriver can't drive: Finder, Explorer, a file manager, the Dock, a real drag and the OS's own recent lists. Record each run in the PR that changes how files open: the OS and version, the bundle, and each row's result.

## Build a dev bundle

```sh
cargo xtask desktop-frontend
pnpm --filter @laminapdf/desktop exec tauri build --debug --config src-tauri/tauri.bundle.conf.json --bundles app   # macOS: target/debug/bundle/macos/Lamina PDF.app
pnpm --filter @laminapdf/desktop exec tauri build --debug --config src-tauri/tauri.bundle.conf.json --bundles nsis  # Windows
pnpm --filter @laminapdf/desktop exec tauri build --debug --config src-tauri/tauri.bundle.conf.json --bundles deb   # Linux
```

Install it (drag the app to Applications, run the installer, or `sudo apt install ./….deb`). On macOS, `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "<app>"` registers a bundle that isn't in Applications.

## Checks

Use three files: one plain (`fixtures/golden/examples/invoice.pdf`), one whose name has a space and non-ASCII letters (`Relevé de compte 2026.pdf`), and one that isn't a PDF (`notes.txt`). On Windows, also put a copy under a folder path longer than 260 characters, and one on a network share.

| # | Do | Expect |
| --- | --- | --- |
| 1 | With the app closed, choose Lamina PDF in "Open with" for the plain PDF. | The app starts and shows the file. |
| 2 | With the app running, open `Relevé de compte 2026.pdf` with "Open with" → Lamina PDF. | The running window comes to the front and shows it. The process list holds one Lamina PDF (plus its engine). |
| 3 | Drop the plain PDF onto the window, on the home screen and over an open document. | "Drop to open the PDF" shows while dragging; the drop opens the file, and no failure page or second message follows (the webview's own drop handler must not fire too). |
| 4 | Drop `notes.txt` onto the window. | "Only PDF files open in Lamina PDF" shows while dragging; a toast names `notes.txt`; nothing opens. |
| 5 | Drop two PDFs at once. | The overlay says it opens the last of them, and it does. |
| 6 | macOS: drop the PDF onto the Dock icon, with the app running and with it closed. | The file opens. |
| 7 | macOS: `open -a "Lamina PDF" "Relevé de compte 2026.pdf"` with the app running. | The running window shows it. |
| 8 | Windows: pin the app to the taskbar, then "Open with" from Explorer. | The running window shows it. |
| 9 | Windows: open the long-path copy and the network-share copy. | Both open. |
| 10 | With the app running, start its binary again with the path of a PDF that doesn't exist. | A toast names the file; the window keeps what it shows. |
| 11 | Check the default PDF app in the OS's settings after installing. | It is unchanged: Lamina PDF is listed as able to open PDFs but isn't the default. (Windows too, even where no default was ever chosen: both installers register it in "Open with" only.) |

## Recent lists

Open two PDFs one after the other, then check:

| # | Do | Expect |
| --- | --- | --- |
| 12 | macOS: right-click the Dock icon. | Both files are under its recent documents, newest first. |
| 13 | Windows: right-click the taskbar icon (pinned from the Start menu shortcut the installer made). | Both files are in the Jump List's Recent section. |
| 14 | Linux (GNOME): open Files ▸ Recent. | Both files are there. |
| 15 | Press Clear list on the start window, then repeat 12–14. | Lamina PDF's own lists are empty. On Windows, a `.txt` opened in Notepad beforehand is still in File Explorer's Recent items. |
| 16 | Turn off Settings ▸ Files ▸ Remember recent files, open a PDF, then repeat 12–14. | Nothing new is listed anywhere. |

## Pictures in Edit mode

The e2e runs drop a picture through `e2e_drop` and copy one through `e2e_copy_picture`, which stand in for the OS. Check the real drag and the real clipboard by hand, with a PDF open in Edit mode and four pictures: a PNG, a JPEG, a GIF and an iPhone's HEIC photo.

| # | Do | Expect |
| --- | --- | --- |
| 17 | Drag the PNG from Finder, Explorer or the file manager over the page. | "Drop to place the picture" shows while dragging; the drop places the picture centred where it was dropped, selected, as one unsaved edit. |
| 18 | Drop the GIF, then the HEIC photo. | The GIF is placed. macOS places the HEIC photo too; Windows and Linux can't decode it, so a dialog names the file and asks for a JPEG or PNG. |
| 19 | Switch to View mode and drop the PNG. | "Only PDF files open in Lamina PDF" shows while dragging; a toast names the file; nothing is placed. |
| 20 | In Edit mode, copy the JPEG in Finder, Explorer or the file manager, click the page and press ⌘V or Ctrl+V. | The picture is placed on the page in view. |
| 21 | Copy part of a picture in an image editor or a browser (Copy Image), then press ⌘V or Ctrl+V on the page. Then type into a text box and paste there. | The pixels are placed as "Pasted picture.png"; in the text box, Paste pastes text as usual and places nothing. |
