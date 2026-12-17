// Remote files from `#url=` links, against the local remote host (remote-host.ts): a large file
// opens after reading a small part of it with Range requests; a host without range support is read
// whole; a host without CORS headers gets the explanation, never a proxy; the fragment's format
// (an unencoded link refused, plain http refused by a production build, `page=`); a change of
// `page` alone never opens the document again; and a closed link reopens from the palette.

import { readFileSync } from "node:fs";
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, describe, expect, inject, it } from "vitest";
import { BROWSER, launch } from "./browser.ts";
import { load as loadPage, type Watched } from "./reader.ts";
import { largePdf, type RemoteHost, startRemoteHost } from "./remote-host.ts";

const origin = inject("origin");
const CORPUS = new URL("../../../fixtures/corpus/", import.meta.url);
const BIG = largePdf(50);

/** The link that opens `url`, as the share button writes it. */
const link = (url: string, page?: number) =>
  `/#url=${encodeURIComponent(url)}${page === undefined ? "" : `&page=${page}`}`;

/** The page input's value: the label of the page the viewer shows (outline.pdf's are i, A-1, A-2). */
const shownPage = (page: Page) => page.getByRole("textbox", { name: "Page" }).inputValue();

describe(`remote files in ${BROWSER}`, () => {
  let browser: Browser;
  let host: RemoteHost;

  beforeAll(async () => {
    browser = await launch();
    host = await startRemoteHost();
    host.add("big.pdf", BIG);
    host.add("hello.pdf", readFileSync(new URL("hello.pdf", CORPUS)));
    host.add("outline.pdf", readFileSync(new URL("outline.pdf", CORPUS)));
    // Files that are not what their address says, and a PDF whose type says nothing useful.
    host.add("page.pdf", Buffer.from("<!doctype html><title>Sign in</title><script>alert(1)</script>"), "text/html");
    host.add("script.pdf", Buffer.from("alert(document.cookie);\n".repeat(80)), "application/pdf");
    host.add("octet.pdf", readFileSync(new URL("hello.pdf", CORPUS)), "application/octet-stream");
  });

  afterAll(async () => {
    await browser?.close();
    await host?.close();
  });

  const load = (path: string, home = false): Promise<Watched> =>
    loadPage(browser, origin, path, undefined, { ignoreHTTPSErrors: true, home });

  /** Requests to `path` on the host since `from`. */
  const served = (path: string, from = 0) => host.requests.slice(from).filter((r) => r.path === path);

  /** Fails unless the page made no CSP violation and asked no origin but the host; then closes it. */
  async function clean(watched: Watched): Promise<void> {
    expect(await watched.violations()).toEqual([]);
    expect(watched.foreign.filter((url) => new URL(url).origin !== host.origin)).toEqual([]);
    await watched.page.close();
  }

  it("renders page 1 of a 50 MB file after reading less than a quarter of it", async () => {
    const from = host.requests.length;
    const watched = await load(link(`${host.origin}/cors/ranges/big.pdf`));
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await expect.poll(() => watched.page.title()).toBe("big.pdf · Lamina PDF");
    const sent = served("/cors/ranges/big.pdf", from).reduce((sum, r) => sum + r.sent, 0);
    expect(sent).toBeGreaterThan(0);
    expect(sent).toBeLessThan(BIG.length / 4);
    await clean(watched);
  });

  it("reads a file whole from a host that ignores Range", async () => {
    const from = host.requests.length;
    const watched = await load(link(`${host.origin}/cors/whole/hello.pdf`));
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    const gets = served("/cors/whole/hello.pdf", from).filter((r) => r.method === "GET");
    expect(gets).toHaveLength(1);
    await clean(watched);
  });

  it("explains a host that doesn't let other sites read the file, and links to it", async () => {
    const url = `${host.origin}/plain/hello.pdf`;
    const watched = await load(link(url));
    const { page } = watched;
    await page.getByRole("heading", { name: "This site doesn't let other sites read the file" }).waitFor();
    const open = page.getByRole("link", { name: "Open the link in a new tab" });
    expect(await open.getAttribute("href")).toBe(url);
    expect(await open.getAttribute("rel")).toBe("noreferrer noopener");
    expect(await page.evaluate(() => document.activeElement?.textContent)).toBe("Open the link in a new tab");
    await page.getByText(url.slice(url.indexOf("/plain"))).waitFor();
    await page.getByRole("button", { name: "Try again" }).click();
    await page.getByRole("heading", { name: "This site doesn't let other sites read the file" }).waitFor();
    expect(await watched.violations()).toEqual([]);
    await page.close();
  });

  it("opens a link whose address holds &page= at the address's own page", async () => {
    // The host ignores the query; `page=2` inside it is the remote address's, `page=3` ours.
    const url = `${host.origin}/cors/ranges/outline.pdf?x=1&page=2`;
    const watched = await load(link(url, 3));
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await expect.poll(() => shownPage(watched.page)).toBe("A-2");
    await clean(watched);
  });

  it("opens a link at its named destination", async () => {
    const watched = await load(`${link(`${host.origin}/cors/ranges/outline.pdf`)}&nameddest=chapter2`);
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await expect.poll(() => shownPage(watched.page)).toBe("A-1");
    await watched.page.evaluate(() => {
      location.hash = location.hash.replace("nameddest=chapter2", "nameddest=appendix");
    });
    await expect.poll(() => shownPage(watched.page)).toBe("A-2");
    await clean(watched);
  });

  it("moves within the open document when only the page changes, and never opens it again", async () => {
    const path = "/cors/ranges/outline.pdf";
    const from = host.requests.length;
    const watched = await load(link(`${host.origin}${path}`));
    const { page } = watched;
    await page.locator(".web-viewer canvas").first().waitFor();
    const probes = () => served(path, from).filter((r) => r.headers.range === "bytes=-65536").length;
    expect(probes()).toBe(1);
    await page.evaluate(() => {
      location.hash = `${location.hash}&page=2`;
    });
    await expect.poll(() => shownPage(page)).toBe("A-1");
    await page.goBack();
    await expect.poll(() => page.evaluate(() => location.hash.includes("page="))).toBe(false);
    await page.goForward();
    await expect.poll(() => shownPage(page)).toBe("A-1");
    expect(probes()).toBe(1);
    await clean(watched);
  });

  it("refuses a link whose address isn't encoded, instead of guessing where it ends", async () => {
    const watched = await load(`/#url=${host.origin}/cors/ranges/hello.pdf?x=1&page=2`);
    const { page } = watched;
    await page.getByText("This link's document address isn't encoded").waitFor();
    expect(host.requests.some((r) => r.path.includes("hello.pdf?x=1"))).toBe(false);
    await page.getByRole("button", { name: "Open a file instead" }).click();
    await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
    // The link is dropped from the address, so a reload shows the home screen.
    await expect.poll(() => page.evaluate(() => location.hash.includes("url="))).toBe(false);
    await clean(watched);
  });

  it("says an address that answers with a web page isn't a PDF, and runs nothing from it", async () => {
    const url = `${host.origin}/cors/ranges/page.pdf`;
    const watched = await load(link(url));
    const { page } = watched;
    await page.getByRole("heading", { name: "That address is a web page, not a PDF" }).waitFor();
    const open = page.getByRole("link", { name: "Open the link in a new tab" });
    expect(await open.getAttribute("href")).toBe(url);
    expect(await open.getAttribute("rel")).toBe("noreferrer noopener");
    await clean(watched);
  });

  it("refuses a file that doesn't start as a PDF, whatever it is called and typed", async () => {
    const watched = await load(link(`${host.origin}/cors/whole/script.pdf`));
    const { page } = watched;
    await page.getByRole("heading", { name: "That file isn't a PDF" }).waitFor();
    await page.getByText("Nothing in it was run or saved.", { exact: false }).waitFor();
    await page.getByRole("button", { name: "Open a file instead" }).click();
    await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
    await clean(watched);
  });

  it("reads a file whole from a site that refuses the permission check a Range request needs", async () => {
    const from = host.requests.length;
    const watched = await load(link(`${host.origin}/norange/hello.pdf`));
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    const asked = host.requests.slice(from).filter((r) => r.path === "/norange/hello.pdf");
    expect(asked.some((r) => r.method === "GET" && r.sent > 0)).toBe(true);
    expect(asked.every((r) => r.headers.range === undefined)).toBe(true);
    await clean(watched);
  });

  it("still says a site that allows nothing blocks the reader, after trying a plain download", async () => {
    const watched = await load(link(`${host.origin}/plain/hello.pdf`));
    await watched.page.getByRole("heading", { name: "This site doesn't let other sites read the file" }).waitFor();
    await watched.page.close();
  });

  it("opens a real PDF the host calls application/octet-stream", async () => {
    const watched = await load(link(`${host.origin}/cors/ranges/octet.pdf`));
    await watched.page.locator(".web-viewer canvas").first().waitFor();
    await clean(watched);
  });

  /** Pastes `text` into the page as the clipboard would, with nothing focused. */
  const paste = (page: Page, text: string) =>
    page.evaluate((value) => {
      const data = new DataTransfer();
      data.setData("text/plain", value);
      const event = new Event("paste", { bubbles: true, cancelable: true });
      Object.defineProperty(event, "clipboardData", { value: data });
      document.body.dispatchEvent(event);
    }, text);

  it("opens an address typed into the command palette, and puts it in the page's address", async () => {
    const url = `${host.origin}/cors/ranges/hello.pdf`;
    const from = host.requests.length;
    const watched = await load("/", true);
    const { page } = watched;
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").fill(`Open from URL ${url}`);
    await page.getByRole("option", { name: /Open hello\.pdf from 127\.0\.0\.1/ }).waitFor();
    await page.keyboard.press("Enter");
    await page.locator(".web-viewer canvas").first().waitFor();
    expect(await page.evaluate(() => decodeURIComponent(location.hash))).toBe(`#url=${url}`);
    expect(served("/cors/ranges/hello.pdf", from).length).toBeGreaterThan(0);
    await clean(watched);
  });

  it("asks for an address on the shortcut, refuses a plain http one, and opens an https one", async () => {
    const watched = await load("/", true);
    const { page } = watched;
    await page.keyboard.press("ControlOrMeta+Shift+L");
    const field = page.getByRole("dialog").getByRole("combobox");
    await field.waitFor();
    await page.getByRole("dialog").getByText("A web address starting with https://").waitFor();
    await field.fill("http://example.com/a.pdf");
    await field.press("Enter");
    await page.getByRole("dialog").getByText("Lamina PDF opens only secure addresses.").waitFor();
    await field.fill(`${host.origin}/cors/ranges/hello.pdf`);
    await field.press("Enter");
    await page.locator(".web-viewer canvas").first().waitFor();
    await clean(watched);
  });

  it("asks for the address when the command is chosen from the palette without one", async () => {
    const watched = await load("/", true);
    const { page } = watched;
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").fill("open from url");
    await page.keyboard.press("Enter");
    await page.getByRole("dialog").getByText("A web address starting with https://").waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").waitFor({ state: "hidden" });
    await clean(watched);
  });

  it("asks before a pasted link is read, then opens it on Open", async () => {
    const url = `${host.origin}/cors/ranges/hello.pdf?pasted=open`;
    const from = host.requests.length;
    const watched = await load("/", true);
    const { page } = watched;
    await paste(page, url);
    await page.getByText(/Open hello\.pdf from 127\.0\.0\.1:\d+\?/).waitFor();
    expect(host.requests.length).toBe(from);
    await page.getByRole("button", { name: /^Open/ }).click();
    await page.locator(".web-viewer canvas").first().waitFor();
    expect(served("/cors/ranges/hello.pdf", from).length).toBeGreaterThan(0);
    await clean(watched);
  });

  it("asks the host nothing when a pasted link is cancelled", async () => {
    const url = `${host.origin}/cors/ranges/hello.pdf?pasted=cancel`;
    const from = host.requests.length;
    const watched = await load("/", true);
    const { page } = watched;
    await paste(page, url);
    await page.getByText(/Open hello\.pdf from 127\.0\.0\.1:\d+\?/).waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Choose a file" }).waitFor();
    expect(host.requests.length).toBe(from);
    await paste(page, "javascript:alert(1)");
    await paste(page, `see ${url}`);
    expect(await page.getByText("Open hello.pdf").count()).toBe(0);
    expect(host.requests.length).toBe(from);
    await clean(watched);
  });

  it("refuses plain http, even to localhost, in a production build", async () => {
    const watched = await load(link("http://localhost:9/doc.pdf"));
    await watched.page.getByText("This link points to an http:// address.").waitFor();
    await clean(watched);
  });

  it("opens the newest other link from the palette's Open recent while a document is open", async () => {
    const earlier = `${host.origin}/cors/ranges/outline.pdf?recent=earlier`;
    const current = `${host.origin}/cors/ranges/hello.pdf?recent=current`;
    const watched = await load(link(earlier));
    const { page } = watched;
    await page.locator(".web-viewer canvas").first().waitFor();
    await page.evaluate((hash) => {
      location.hash = hash;
    }, link(current).slice(1));
    await expect.poll(() => page.evaluate(() => decodeURIComponent(location.hash))).toBe(`#url=${current}`);
    await page.locator(".web-viewer canvas").first().waitFor();
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").fill("open recent");
    await page.getByRole("option", { name: /^Open recent/ }).waitFor();
    await page.keyboard.press("Enter");
    await expect.poll(() => page.evaluate(() => decodeURIComponent(location.hash))).toBe(`#url=${earlier}`);
    await page.locator(".web-viewer canvas").first().waitFor();
    await clean(watched);
  });

  it("reopens a closed link from the palette's Open recent, in every browser", async () => {
    const url = `${host.origin}/cors/ranges/hello.pdf?recent=palette`;
    const watched = await load(link(url));
    const { page } = watched;
    await page.locator(".web-viewer canvas").first().waitFor();
    await page.getByRole("button", { name: /^Close / }).click();
    await page.getByRole("heading", { name: "Open a PDF" }).waitFor();
    await page.getByRole("button", { name: /^Commands/ }).click();
    await page.getByRole("dialog").getByRole("combobox").fill("open recent");
    await page.getByRole("option", { name: /^Open recent/ }).waitFor();
    await page.keyboard.press("Enter");
    await page.locator(".web-viewer canvas").first().waitFor();
    expect(await page.evaluate(() => decodeURIComponent(location.hash))).toBe(`#url=${url}`);
    await clean(watched);
  });
});
