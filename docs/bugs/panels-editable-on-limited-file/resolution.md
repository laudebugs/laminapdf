# Resolution: the panels disable what the limits forbid, under the reason

[Detail](detail.md).

## The fix

The two panels and the Named destinations dialog take a `locked` reason, as Edit mode's inspector does. When it is set, they keep their controls, disabled, and show the reason above them in a warning notice, which tells people to enter the permissions password.

- **Attachments:** the shared Attachments tab reads the edit session from the view it is given. In Organise, a session that is blocked, or a file that forbids `edit`, disables Add file…, the description and relationship fields, and Delete attachment. It also hides the drop zone. The web reader and the desktop app share this tab, and both tell their edit session what the file forbids, so both lock it.
- **Bookmarks:** the web reader's Outline editing reads `organise` from the session's `forbidden` and passes the bookmark editor its own reason ("This file's permissions don't allow changing its bookmarks"). The editor treats `locked` as read-only. Add bookmark, Create a contents page and the style controls are disabled; rows lose their drag handles, and keys and double clicks change nothing. The editor's read-only state now also follows a session that becomes blocked; before, the web reader read that state only when the editor rendered. The desktop app has no bookmark editor yet.
- **Named destinations:** their changes need bit 4, so on any limited file the dialog keeps Go to and disables Rename, Delete and Add, under the reason that the content can't change.

Both follow the session as it changes, so Enter the permissions password… unlocks them at once. Unlocking a shown bookmark editor exposed a second bug. The bookmark tree passed React Aria its drag hooks only while it was editable, and the tree calls those hooks only when it has them. A tree that became editable while shown therefore changed its hooks between renders, and React stopped with error #311. The editor now always passes the drag hooks, which are disabled while it is read-only.

## The tests that prove it

- **In the browser, as a person uses it:** the reader's protect scenario "disables the bookmarks' and the attachments' changes a file's limits forbid, until Enter the permissions password… lifts them" opens a limited copy of a file with attachments and one with bookmarks. It checks that each panel's controls, and the Named destinations dialog's, are disabled under the reason, and that axe finds nothing serious. Then it lifts the limits and adds a bookmark. That last step failed with React error #311 before the drag hooks were always passed.
- **The components:** `locked-panels.browser.test.tsx` checks each panel with and without a reason.
- **The gallery:** a state for each panel with its reason, which the accessibility suite checks with the others.

## Left for later

The desktop app's bookmark editor will need the same `locked` reason when it lands.
