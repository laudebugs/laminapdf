// The attributes a PDF form's password field carries, so browsers and password managers leave it
// alone: its value isn't a sign-in to fill, suggest or save. The same set as @laminapdf/ui's
// PASSWORD_INPUT_ATTRIBUTES; `fixtures/security/password-input-attributes.json` holds it, and
// both packages' tests compare theirs with it.

/** Each attribute's name and value, set on an `<input type="password">`. */
export const PASSWORD_FIELD_ATTRIBUTES: Readonly<Record<string, string>> = {
  autocomplete: "off",
  "data-1p-ignore": "",
  "data-lpignore": "true",
  "data-bwignore": "",
  "data-form-type": "other",
};
