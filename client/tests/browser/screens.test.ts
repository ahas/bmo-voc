import { afterAll, afterEach, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";

import { chromium } from "playwright-core";

import { stoodUp } from "./host";
import { KO, word } from "../words";
import { CONTEXT, MAKER, MAKER_REPLY, SEEDED_TITLE, SENDER } from "./stand-in";

import type { Browser, BrowserContext, Locator, Page } from "playwright-core";
import type { Host } from "./host";

// The flows of the voc screens whose break would lose or leak what a person wrote (`docs/design.md`, 「The console」),
// over the dev host relaying to a stand-in of the service, at a desktop's width: a sender sends a report with a file
// and follows up the maker's answer, seeing none of the maker's controls, and the maker moves its state and answers.
// Skipped where the browser build is not on the machine.

const ready = existsSync(chromium.executablePath());

const HOST_MS = 900_000;
const TEST_MS = 120_000;
// How long the screen is given to follow a press.
const FOLLOWS_MS = 30_000;

const say = (key: string, values: Record<string, string> = {}): string =>
  Object.entries(values).reduce((text, [name, value]) => text.replace(`{${name}}`, value), word(KO, key) as string);

let host: Host | null = null;
let browser: Browser;

beforeAll(async () => {
  if (!ready) return;

  host = await stoodUp();
  browser = await chromium.launch();

  // The first pages a dev host serves may reload themselves under the reader while it finds the packages the
  // screens import; each screen is asked for once before the tests read it.
  const page = await browser.newPage();

  for (const path of ["/voc", "/voc/r-1"]) {
    await page.goto(`${host.address}${path}`);
    await page.getByRole("heading", { name: SEEDED_TITLE }).or(page.getByRole("link", { name: new RegExp(SEEDED_TITLE) })).first().waitFor({ timeout: HOST_MS });
  }

  await page.close();
}, HOST_MS);

afterAll(async () => {
  await browser?.close();
  await host?.down();
}, HOST_MS);

// The browser context the running test opened, closed after it however it ended.
let standing: BrowserContext | null = null;

afterEach(async () => {
  await standing?.close();
  standing = null;
});

/** A page of its own, so nothing one test read stands in another's. */
async function opened(path: string): Promise<Page> {
  standing = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: "ko-KR", timezoneId: "Asia/Seoul" });

  const page = await standing.newPage();

  page.setDefaultTimeout(FOLLOWS_MS);
  await page.goto(`${host!.address}${path}`);

  return page;
}

/** A report's link in a list, by its title. */
const reportLink = (page: Page, title: string): Locator => page.getByRole("link", { name: new RegExp(title) });

describe.skipIf(!ready)("a report through the screens", () => {
  test("is sent with a file and lands on its thread", async () => {
    host!.service.reset();
    const page = await opened("/voc");

    await reportLink(page, SEEDED_TITLE).waitFor();

    // The person came to the screen from another of the console's, and went into a report and back before writing.
    await page.evaluate((from) => window.history.replaceState({ ...(window.history.state as object), back: from }, ""), CONTEXT.path);
    await page.reload();
    await reportLink(page, SEEDED_TITLE).click();
    await page.getByRole("heading", { name: SEEDED_TITLE }).waitFor();
    await page.goBack();
    await reportLink(page, SEEDED_TITLE).waitFor();

    await page.getByRole("button", { name: say("voc.action.new_report") }).click();

    const dialog = page.getByRole("dialog");

    await dialog.getByRole("radio", { name: say("voc.kind.suggestion") }).click();
    await dialog.getByRole("textbox", { name: new RegExp(say("voc.label.title")) }).fill("Search is slow");
    await dialog.getByRole("textbox", { name: new RegExp(say("voc.label.body")) }).fill("It takes **ten** seconds.\n\n![trace](https://example.invalid/trace.png)");
    await dialog.locator("[data-file-picker]").setInputFiles({ name: "trace.txt", mimeType: "text/plain", buffer: Buffer.from("trace lines") });
    await dialog.getByText("trace.txt").waitFor();
    await dialog.getByRole("button", { name: say("voc.action.send"), exact: true }).click();

    await page.getByRole("heading", { name: "Search is slow" }).waitFor();
    expect(new URL(page.url()).pathname).toBe("/voc/r-2");
    expect(await page.getByRole("link", { name: say("voc.aria.download", { name: "trace.txt" }) }).isVisible()).toBe(true);
    expect(await page.locator("strong", { hasText: "ten" }).isVisible()).toBe(true);
    // A picture written into the body is fetched from nowhere: a report's pictures are its attachments.
    expect(await page.locator('img[src^="https:"]').count()).toBe(0);

    const sent = host!.service.asked.findLast((call) => call.method === "POST" && call.path === "/reports")!.body as { report: { kind: string; title: string; context: typeof CONTEXT }; files: string[] };

    expect(sent.report.kind).toBe("suggestion");
    expect(sent.report.title).toBe("Search is slow");
    expect(sent.files).toEqual(["trace.txt"]);
    expect(sent.report.context.path).toBe(CONTEXT.path);
    expect(sent.report.context.consoleVersion).toBe("dev-host");
    expect(sent.report.context.browser).toContain("Mozilla");
  }, TEST_MS);

  test("is followed up by its sender, who has none of the maker's controls", async () => {
    host!.service.reset();
    const page = await opened("/voc/r-1");
    const makerReply = page.getByRole("article", { name: say("voc.aria.answer_by", { name: MAKER.name }) });

    await makerReply.getByText(MAKER_REPLY).waitFor();
    // Where it was sent from is the maker's to read alone.
    expect(await page.getByRole("heading", { name: say("voc.label.context") }).count()).toBe(0);
    expect(await page.getByLabel(say("voc.aria.state_control"), { exact: true }).count()).toBe(0);

    await page.getByRole("textbox", { name: new RegExp(say("voc.label.follow")) }).fill("It still fails on Fridays.");
    await page.getByRole("button", { name: say("voc.action.follow"), exact: true }).click();
    await page.getByRole("article", { name: say("voc.aria.follow_by", { name: SENDER.name }) }).getByText("It still fails on Fridays.").waitFor();
    expect(host!.service.asked.findLast((call) => call.method === "POST" && call.path === "/reports/r-1/replies")?.body).toEqual({ body: "It still fails on Fridays." });
  }, TEST_MS);

  test("is moved to another state and answered by the maker", async () => {
    host!.service.reset();
    host!.service.side = "maker";
    const page = await opened("/voc");

    await reportLink(page, SEEDED_TITLE).first().click();
    await page.getByRole("heading", { name: say("voc.label.context") }).waitFor();

    await page.getByLabel(say("voc.aria.state_control"), { exact: true }).click();
    await page.getByRole("option", { name: say("voc.state.done"), exact: true }).click();
    await page.locator("[data-state-chip]", { hasText: say("voc.state.done") }).waitFor();
    expect(host!.service.asked.findLast((call) => call.method === "PUT" && call.path === "/reports/r-1/state")?.body).toEqual({ state: "done" });

    await page.getByRole("textbox", { name: new RegExp(say("voc.label.answer")) }).fill("Fixed in the next release.");
    await page.getByRole("button", { name: say("voc.action.answer"), exact: true }).click();
    await page.getByRole("article", { name: say("voc.aria.answer_by", { name: MAKER.name }) }).getByText("Fixed in the next release.").waitFor();
  }, TEST_MS);
});
