import { firefoxProvider } from "@laminapdf/test-utils/firefox";
import { retryOnceAndReport } from "@laminapdf/test-utils/flaky";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";

// Edit mode's overlay in Chromium, Firefox and WebKit: what a drag writes to the DOM a frame at a
// time, and the box being typed into kept across an edit. Firefox gets its own data folder
// (firefoxProvider in @laminapdf/test-utils). A default export because Vitest reads one.
const firefox = firefoxProvider(new URL("./", import.meta.url));

export default defineConfig({
  test: {
    ...retryOnceAndReport(),
    include: ["test/browser/*.browser.test.ts"],
    browser: {
      enabled: true,
      headless: true,
      provider: playwright(),
      instances: [
        { browser: "chromium", name: "chromium" },
        { browser: "firefox", name: "firefox", provider: firefox },
        { browser: "webkit", name: "webkit" },
      ],
    },
  },
});
