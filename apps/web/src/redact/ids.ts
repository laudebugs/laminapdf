// Redact mode's ids: its mode among the modes, its inspector in the shell's layout and its rail tab.
// The edit session's startup hook (editing.tsx) and the mode both name them, so they live apart.

/** Redact mode's id among the modes. */
export const REDACT = "redact";

/** The redaction mark's inspector, as the shell's layout holds it. */
export const REDACT_INSPECTOR = "redact";

/** The Review tab's id in the rail. */
export const REVIEW_TAB = "review";
