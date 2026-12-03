// The attributes every password field of the interface carries: a PDF's password isn't a sign-in
// to the site, so browsers and password managers are asked not to fill, suggest or save it.
// `autocomplete="off"` for browsers ("current-password" asks to be filled from saved sign-ins,
// "new-password" to generate and save one), and the attributes 1Password, LastPass, Bitwarden and
// Dashlane read to leave a field alone. A browser may still offer to save what was typed; the page
// itself never does.

/** The attributes, to spread onto an `<input type="password">`. */
export const PASSWORD_INPUT_ATTRIBUTES = {
  autoComplete: "off",
  "data-1p-ignore": "",
  "data-lpignore": "true",
  "data-bwignore": "",
  "data-form-type": "other",
} as const;
