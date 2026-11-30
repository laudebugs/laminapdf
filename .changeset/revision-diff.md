---
"@laminapdf/sdk": minor
"@laminapdf/wasm": minor
---

Say what changed after each signature. `doc.validateSignatures(…)` no longer reports `modifications` as `notChecked`: it is `none`, `permittedLtv` (validation data and document timestamps only, allowed at every certification level), `formFill`, `annotations` or `other` with its `findings`. A file the analysis cannot read or bound is `other`, never `none`. `doc.diffRevisions(field)` lists each change with its object, `class`, `reason`, a plain-words `description` and, for a published attack (incremental saving, shadow, evil annotation, sneaky signature, cross-reference tricks), its `pattern`; a visible new signature (`visibleSignature`) and an annotation that draws over the page (`coveringAnnotation`) are named even where the level allows them. `doc.signatureRevision(field)` opens the file as it stood when the signature was made. All of it reads the file alone and ships in the extract and text modules, as validation does.

In Rust, `ModificationLevel` gains `None`, `PermittedLtv`, `FormFill`, `Annotations` and `Other(Vec<RevisionChange>)`, and `laminapdf-sign` gains `diff_revisions`, `signature_revision`, `ChangeClass`, `ChangeReason`, `AttackPattern` and `RevisionChange`. `laminapdf-save` exposes the field-lock reading the planner uses (`FieldLock`, `signature_locks`) and `DocMdpPermission::allows_ltv`.
