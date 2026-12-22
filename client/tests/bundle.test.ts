import { expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { consoleManifest, noticeReaders } from "bmo-ui/shared/console-manifest";

import { WORDED_CODES } from "../app/domain/codes";
import { KINDS, SIDES, STATES } from "../shared/types";
import { EN, KO, PACKS, keysOf, word } from "./words";

// The bundle as the contract holds it (bmo-ui's `docs/console-bundles.md`): the words answer in every locale with
// the same keys under the bundle's own namespace, every key a screen writes or builds from a value has its word, every
// code of the API has its words, the notices the service declares have theirs and ring the account each is for.
// The manifest is the service's, read through bmo-ui's own reading.

const ROOT = join(import.meta.dirname, "..");

/** Every source file the bundle's build reads. */
function sources(folder: string, extension: string): string[] {
  return readdirSync(join(ROOT, folder), { recursive: true })
    .map(String)
    .filter((file) => file.endsWith(extension))
    .map((file) => join(ROOT, folder, file));
}

/** The section of `docs/api.md` under a heading, to its next heading of the same level. */
function apiSection(heading: string): string {
  const api = readFileSync(join(ROOT, "..", "docs", "api.md"), "utf8");
  const from = api.indexOf(`## ${heading}`);

  return api.slice(from, api.indexOf("\n## ", from + 1));
}

test("every word pack holds the same keys, all under the bundle's name", () => {
  const en = keysOf(EN);

  expect(Object.keys(PACKS).sort()).toEqual(["en", "ja", "ko", "zh-CN"]);
  expect(en.length).toBeGreaterThan(60);

  for (const [locale, pack] of Object.entries(PACKS)) expect(keysOf(pack).sort(), locale).toEqual(en.sort());
  expect(en.every((key) => key.startsWith("voc."))).toBe(true);
});

test("every pack's word fills the same placeholders as the English one", () => {
  const placeholders = (said: unknown): string[] => [...String(said).matchAll(/\{([a-zA-Z_]+)\}/g)].map((match) => match[1]!).sort();

  for (const [locale, pack] of Object.entries(PACKS)) {
    for (const key of keysOf(EN)) expect(placeholders(word(pack, key)), `${locale} ${key}`).toEqual(placeholders(word(EN, key)));
  }
});

test("every error code of the API a screen can meet has its words", () => {
  const section = apiSection("Codes");
  const codes = [...section.matchAll(/^\| `([a-z-]+)` \|/gm)].map((match) => match[1]!);
  // The common codes the section names before its table.
  const common = [...section.slice(0, section.indexOf("\n|")).matchAll(/`([a-z-]+)`/g)].map((match) => match[1]!);

  expect(codes.length).toBeGreaterThan(4);

  for (const code of new Set([...codes, ...common])) expect(WORDED_CODES as readonly string[], code).toContain(code);
});

test("every notice kind the API names rings in words of every pack", () => {
  const console = apiSection("Console");
  const kinds = [...console.slice(console.indexOf("notice kinds")).matchAll(/`((?:report|inbox)\.[a-z]+)`/g)].map((match) => match[1]!);

  expect(new Set(kinds).size).toBe(3);

  for (const kind of kinds) {
    for (const pack of Object.values(PACKS)) expect(word(pack, `voc.notice.${kind}.title`), kind).toBeString();
  }
});

test("every key a screen writes or builds from a value has its words", () => {
  const written = new Set<string>();

  for (const file of [...sources("app", ".vue"), ...sources("app", ".ts"), ...sources("shared", ".ts")]) {
    for (const match of readFileSync(file, "utf8").matchAll(/["'`](voc\.[a-zA-Z0-9_.-]+)["'`]/g)) written.add(match[1]!);
  }

  expect(written.size).toBeGreaterThan(40);

  const built = [
    ...KINDS.map((kind) => `voc.kind.${kind}`),
    ...STATES.map((state) => `voc.state.${state}`),
    ...SIDES.map((side) => `voc.side.${side}`),
    ...WORDED_CODES.map((code) => `voc.code.${code}`)
  ];

  // Every pack holds the same keys, so the Korean one answers for all of them.
  for (const key of [...written, ...built]) {
    const value = word(KO, key);

    expect(value, `${key} has no Korean word`).toBeString();
    expect((value as string).trim()).not.toBe("");
  }
});

test("each notice rings the account it is for", () => {
  // The service's declaration, filled with the files the console face names, read by bmo-ui's own reading.
  const declared = JSON.parse(readFileSync(join(ROOT, "..", "src", "console.json"), "utf8")) as Record<string, unknown>;
  const manifest = consoleManifest({ ...declared, layer: "1", bundle: "/console/bundle.js", words: "/console/words.json" });
  const member = { reportId: "a1", sender: "17", maker: "42", title: "Told", kind: "bug" };

  expect(manifest.pushKinds.length).toBe(3);
  for (const kind of manifest.pushKinds) {
    expect(noticeReaders(manifest, kind, member), kind).toEqual({ account: kind === "report.answered" ? "17" : "42" });
    expect(noticeReaders(manifest, kind, { reportId: "a1" }), kind).toEqual({ account: null });
  }
});
