# Resolution: the macOS desktop session scenario fails now and then: the second file never opens

[Diagnosis](detail.md).

## The fix

`open()` in `apps/desktop/e2e/app.ts` opens the next file by choosing File ▸ Open a file… through `menuClick`, as the other scenarios choose menu items, instead of pressing ⌘O or Ctrl+O. `e2e_menu_click` focuses the window first and runs the menu's command in the app, so no key press is left to get lost. No scenario tests the accelerator itself (`menus.e2e.ts` checks that the menu lists it), and the app is unchanged.

## How it was checked

The fix can only be judged by CI's macOS job over several runs: it failed on three of the last four `main` runs. If `page 1 wasn't drawn again` comes back, the cause is elsewhere, and #740 stays open.
