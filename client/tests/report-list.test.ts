import { expect, mock, test } from "bun:test";
import { ref } from "vue";

import type { ReportSummary } from "../shared/types";

// The list a screen reads a page at a time, over stand-ins of the screens' own store and service.

type Page = { items: ReportSummary[]; more: boolean };

const asked: number[][] = [];
let answers: (Page | Error)[] = [];
const me = ref({ user: "u-9", side: "maker" });

mock.module("../app/composables/useVoc", () => ({
  useVoc: () => ({
    me,
    readWords: (error: Error) => `words: ${error.message}`,
    api: {
      reports: async (_filter: unknown, after: number, limit: number) => {
        asked.push([after, limit]);
        const answer = answers.shift()!;

        if (answer instanceof Error) throw answer;

        return answer;
      }
    }
  })
}));
// A store of its own to each list, so nothing one test read stands in the other's.
mock.module("../app/composables/shared", () => ({ createAppComposable: (composable: () => unknown) => composable }));

const { useReportList } = await import("../app/composables/useReportList");

const page = (more: boolean, ...ids: string[]): Page => ({ items: ids.map((id) => ({ id }) as ReportSummary), more });

test("the next page follows without a repeat, and one that fails keeps the reports read and can be read again", async () => {
  const list = useReportList(() => ({}));
  const shown = (): string[] => list.items.value.map((item) => item.id);

  answers = [page(true, "r-1", "r-2"), new Error("broke"), page(false, "r-2", "r-3")];
  asked.length = 0;
  await list.again();

  await expect(list.next()).rejects.toThrow("broke");
  expect(shown()).toEqual(["r-1", "r-2"]);
  expect(list.more.value).toBe(true);

  await list.next();
  expect(shown()).toEqual(["r-1", "r-2", "r-3"]);
  expect(list.more.value).toBe(false);
  expect(asked).toEqual([[0, 50], [2, 50], [2, 50]]);
});

test("a list that could not be read says why, until a read goes through", async () => {
  const list = useReportList(() => ({}));

  answers = [new Error("broke"), page(false, "r-1")];
  await list.again();

  expect(list.failure.value).toBe("words: broke");
  expect(list.read.value).toBe(false);

  await list.again();
  expect(list.failure.value).toBeNull();
  expect(list.items.value.map((item) => item.id)).toEqual(["r-1"]);
});
