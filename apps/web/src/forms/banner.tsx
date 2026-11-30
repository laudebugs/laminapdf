// The banner a signature calls for while a form is filled or designed: a certification that permits
// no change, or usage rights that don't cover the change. It names what saving breaks and offers
// Save a copy… (Paper P01, P05).

import { Button, Notice } from "@laminapdf/ui";
import { laterMessage, restrictionsOf, SignatureDetails } from "@laminapdf/ui/editing";
import type { ReactNode } from "react";
import type { SaveFlow } from "../save-flow.ts";
import type { FormBanner } from "./rules.ts";

/** The banner for `banner`; saving goes through `flow`. */
export function ConstraintBanner({ banner, flow }: { banner: FormBanner; flow: SaveFlow }): ReactNode {
  const copy = flow.copyTitle().replace(/…$/, "");
  const certified = banner.kind === "certified";
  return (
    <section className="web-form-banner" aria-label={laterMessage("form.banner")}>
      <Notice tone="danger" title={laterMessage(certified ? "form.certified.title" : "form.usageRights.title")}>
        {laterMessage(certified ? "form.certified.body" : "form.usageRights.body", { copy })}
      </Notice>
      <Button size={30} onPress={() => void flow.copy()}>
        {flow.copyTitle()}
      </Button>
      <SignatureDetails restrictions={restrictionsOf(banner.violations)} />
    </section>
  );
}
