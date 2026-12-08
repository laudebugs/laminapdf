# The bookmarks and attachments panels let people try edits a file's limits forbid

[Resolution](resolution.md). Reported in [#953](https://github.com/laudebugs/laminapdf/issues/953).

## What we saw

Open a protected file whose limits forbid assembling it (bit 11) or changing its content (bit 4), without its permissions password. Edit mode, Organise's page tools and Fill & Sign disable what the limits forbid and say why. The Outline tab's bookmark editor and the Attachments tab in Organise didn't: Add bookmark, a drag of a bookmark, Add file…, a file's description and relationship, and Delete attachment all looked ready to use. The viewer's worker and the desktop engine refuse such an edit (`edit-forbidden`), so the file was safe, but each try ended in a toast after the fact.

## How to reproduce

Protect any file with limits (Protect document…, Limit printing, copying and editing, untick Insert, rotate or delete pages), save it, and open the saved copy:

- **Bookmarks:** Outline › Edit bookmarks shows Add bookmark enabled and a drag handle on each row.
- **Attachments:** in Organise, the Attachments tab shows Add file…, the description and relationship fields, and Delete attachment enabled. Limits always forbid changing the content, so this happens with any limits.

## Cause

ISO 32000-2, Table 22 gives bit 11 the right to assemble the document, which includes creating outline items, and bit 4 the right to modify it otherwise. So the outline's ops need bit 11 (`organise`), and the attachments' and named destinations' ops need bit 4 (`edit`), as `fixtures/security/op-permissions.json` records. The edit session knows which tools the file forbids (`forbidden`, since #939), and the commands of Edit, Organise and Fill & Sign read it. The two panels were built before that and never read it. The bookmark editor's one read-only switch followed only a blocked session, and the attachments panel had no read-only state in Organise at all.
