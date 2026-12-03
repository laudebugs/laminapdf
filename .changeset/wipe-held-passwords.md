---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

The engine now overwrites more of the passwords it holds. Rust's `OpenOptions`, its clones and `Document::reopen_options` wipe their password when dropped, and so does a `MergeInput`.

**Breaking, in Rust:** `MergeInput::password` is now an `Option<Secret>` instead of an `Option<String>`, so `Debug` no longer prints it. `MergeInput::with_password` takes the same arguments as before. If you assigned the field, assign `Some(Secret::new(password))`; if you read it, call `Secret::expose_text`, which is new.

JavaScript strings can't be wiped. The password guide now says which copies stay in memory.
