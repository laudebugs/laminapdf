// Every password field the interface draws asks browsers and password managers to leave it alone:
// `autocomplete="off"` and the ignore attributes of 1Password, LastPass, Bitwarden and Dashlane. A
// PDF's password isn't a sign-in to fill, suggest or save. The scan covers every gallery state and
// the fields the gallery doesn't show: the reader's password prompt and a file card's password.

import { afterEach, describe, expect, it } from "vitest";
import { FileCard } from "../../src/organise/from-file.tsx";
import { PasswordDialog } from "../../src/reader/password-dialog.tsx";
import type { ReaderController } from "../../src/state/reader-controller.ts";
import { EXAMPLES } from "../states.tsx";
import { cleanup, renderIn, settled } from "./render.tsx";

afterEach(cleanup);

const WANTED = {
  autocomplete: "off",
  "data-1p-ignore": "",
  "data-lpignore": "true",
  "data-bwignore": "",
  "data-form-type": "other",
};

/** Each password input in the page, with the attributes it has of those wanted. */
function scanned(): Record<string, string | null>[] {
  return [...document.querySelectorAll<HTMLInputElement>('input[type="password"]')].map((input) =>
    Object.fromEntries(Object.keys(WANTED).map((name) => [name, input.getAttribute(name)])),
  );
}

/** A reader asking for a document's password: one state, so the store doesn't change. */
const ASKING = { phase: "needs-password", file: { name: "Q3.pdf", size: 1 }, wrong: false };
const asking = {
  getState: () => ASKING,
  subscribe: () => () => undefined,
  submitPassword: () => Promise.resolve(),
  cancel: () => undefined,
} as unknown as ReaderController;

const EXTRA = [
  { name: "the reader's password prompt", element: () => <PasswordDialog reader={asking} /> },
  {
    name: "a file card's password",
    element: () => (
      <FileCard
        source={{ name: "appendix.pdf", size: 1, status: "password", wrong: false }}
        onTry={() => undefined}
        onChoose={() => undefined}
      />
    ),
  },
];

describe("password inputs", () => {
  it("in the reader's prompt and a file card are found, and carry the attributes", async () => {
    for (const extra of EXTRA) {
      renderIn(extra.element());
      await settled();
      const found = scanned();
      expect([extra.name, found.length > 0, found]).toEqual([extra.name, true, found.map(() => WANTED)]);
      cleanup();
    }
  });

  it.each(EXAMPLES.map((e) => [`${e.component}: ${e.state}`, e] as const))("%s", async (_name, example) => {
    renderIn(example.element());
    await settled();
    for (const found of scanned()) expect(found).toEqual(WANTED);
  });
});
