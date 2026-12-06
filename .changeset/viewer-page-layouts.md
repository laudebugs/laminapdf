---
"@laminapdf/viewer": minor
---

The viewer shows pages three ways: one continuous column (as before, and still the default), two pages side by side as a book opens, or one page at a time. Choose one with `createViewer`'s new `arrangement` option, or change it later with `viewer.setArrangement("two-up")`. `getState().arrangement` reports the one in use, and `isPageArrangement` checks a value read back from storage. Side by side, the first page stands alone and the rest pair up, each page centred in its row, and fitting to the width fits the pair. One page at a time, Page Down, Page Up and the mouse wheel turn the page once you reach its end, and Home and End go to the first and last page.
