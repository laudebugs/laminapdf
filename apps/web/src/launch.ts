// The launch switch: whether the Beta and Stable channels have launched. Until they have, the
// reader keeps Install Lamina PDF… out of More › More file actions and the command palette, even
// where the browser offers an install. The release that launches the channels flips it, following
// the checklist in apps/web/DEPLOY.md, "Launching the channels".

/** Whether the Beta and Stable channels have launched. */
export const CHANNELS_LAUNCHED = false;

/** Whether the reader offers Install Lamina PDF…: once the channels have launched, and while the browser offers an install. */
export function offersInstall({ launched, browserOffers }: { launched: boolean; browserOffers: boolean }): boolean {
  return launched && browserOffers;
}
