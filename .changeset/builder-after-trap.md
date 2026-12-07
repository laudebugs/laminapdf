---
"@laminapdf/sdk": patch
---

A `Builder` created as the first call after a WebAssembly trap now works. Before, it was made in the fresh instance but recorded as belonging to the trapped one, so its first call threw `instance-reset`, though the error's own advice was to create a new builder.
