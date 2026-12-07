# Changelog: the Lamina PDF desktop app

The desktop reader for Windows and Linux. Each release is tagged `desktop-v<version>`, and its notes page at `laminapdf.com/desktop/releases/<version>`, which the app's What's new opens, carries the same account. macOS follows in a later release, and the Mac App Store build is a separate install.

## Unreleased

- **Read in reader mode.** Tools › Reader mode, the Reader button in the top bar or the R key swaps the pages for one column of text, sized for reading, with figures, formulas and tables shown as pictures of the page. A tagged PDF reads in its tags' order. For any other file, reader mode guesses the order, and the status bar says so. The Reader settings set the text size, line spacing and line length for every document. View original page goes back to a passage's place on its page and outlines it there. Choose Reader mode again, or press Escape, to go back to the pages where you left off.
- **Removing metadata removes it from the whole file.** After Document properties › Remove metadata… (or removing an XMP property), Save rewrites the file, so the old values are gone from every earlier version, not only the newest. Before, Save appended the change and left the old values readable in the file. The dialog says so, and a signed file asks before its signatures go.
- **Find in a document.** Edit › Find (⌘F on macOS, Ctrl+F on Windows and Linux) opens a find bar: type a word and every match is highlighted on the page with a count ("3 of 9"). Enter and Shift+Enter, or Find Next and Find Previous, move between the matches and scroll to each; Match case and Whole words narrow the search. Escape or Close clears the highlights, and so does showing another tab. A file with no text, such as a scan, says so instead of finding nothing.
- **Attach files to a PDF, and save the ones it carries.** The sidebar's Attachments tab lists the files a PDF carries, with each one's details and whether its checksum matches, and Save to disk… writes a file out exactly as it was attached (a program asks first). In Organise, Add file… picks files in your system's dialog and attaches them, and you can change a file's description and relationship or delete it, each one step you can undo. **File › Initial view…** sets how the PDF opens: its page and zoom, the page layout and what shows beside the page.
- **Browse the pages and the bookmarks in a sidebar.** View › Show or hide sidebar (or the sidebar button in the top bar) opens a sidebar beside the document. Its Pages tab shows a thumbnail of every page with the current one marked, and a click goes there. Its Outline tab lists the file's bookmarks, marks the section you are reading, and goes to the one you click; a file without bookmarks says so. The sidebar keeps its width and whether it was open.
- **Several PDFs opened together ask what to do.** Select a few PDFs in Finder or Explorer and open them together, or name them on the command line, and the window asks: Merge into one document, which writes one new file where you choose (a bookmark for each file) and opens it, or Open each in its own tab.
- **Split a document into files, or extract pages**, from Organise's More page actions. Split by number of pages or by ranges: several files go into a folder you choose, and if files of those names are already there you can replace them or keep both under numbered names; a single file, such as extracted pages, is saved where you choose. The files are written by the app itself, and after a split the toast offers to show them in the folder.
- **Save a copy of a change a signature refused.** When Organise stops a change because it would invalidate a certification, the banner now offers Save a copy…: after you agree to lose the signature in the copy, it writes the change to a new file you choose and leaves the open file signed and unchanged.
- **Merge other PDFs into the open document** with Merge documents… in Organise. Add files from your system's dialog, put them in order, choose how their bookmarks and form fields come along, and they are added after the last page as one step you can undo, or written to a new file you choose, leaving the open document as it is.
- **Insert pages from another PDF, or replace pages with its pages**, in Organise from the Insert menu. Pick the file in your system's dialog, see its pages, choose which to bring in and where they go, and the change is one step you can undo. Password-protected files ask for their password first.
- **Read in focus mode** from View › Focus mode or with Ctrl+\ (⌘\ on macOS). Focus mode hides the secondary toolbar and open panels, shows a Focus mode button in the status bar to leave it, and turns off when you press Escape or close the last tab.
- **Check what the app sent over the network** from Tools › Network activity or the status-bar network indicator. The panel lists this session's update checks, update downloads and opt-in crash reports. Each entry holds only the host, purpose, time, size and result — never file paths, document names, URL queries or the install ID. When automatic updates or crash reports are off, the panel says so; in the Mac App Store build, it states that the app has made no network request.
- **Step back and forward through reading history** with Go › Back and Go › Forward, the toolbar buttons, mouse Back/Forward buttons, or the keyboard shortcuts (Alt+Left/Right; ⌘[/⌘] on macOS). Each tab keeps its own history across tab switches, recording page jumps such as Go to page; links and the outline will add entries once they arrive.
- **Choose how the reader looks** from the View settings popover, Settings › Appearance and accessibility or the View menu. Pick a theme (Light, Dark, High contrast or Match the system), an accent colour (Teal, Blue, Plum or Green) and a page appearance (Original, Sepia, Dark or High contrast). Every open window and tab updates at once, and the app remembers your choices across launches.

## 0.1.0

The first beta of the desktop app, for Windows and Linux. It opens PDFs on your own computer: nothing you open is uploaded, and the app works offline.

### What it does

- **Read** PDFs in tabs and windows, on your own computer and offline.
- **Open** a PDF the way your system does: double-click it or choose "Open with". The start window lists your recent files; its Clear list and Settings › Files › Clear recent files empty that list and the system's own.
- **Organise pages** in a grid: move, rotate, duplicate and delete them, then save the file in place.
- **Edit the document's** title, author, subject and keywords.
- **Update itself** once a day from the beta channel; Settings turns the check off.
- **Report crashes only if you agree**: crash reports are off until you turn them on in Settings › Privacy.

### Systems

Windows 11 on x64 or Arm, and Ubuntu 22.04 or later or a supported Fedora, on x64 or Arm. Windows 10 22H2 is untested.
