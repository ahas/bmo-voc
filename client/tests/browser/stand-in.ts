import type { Attachment, Context, Kind, Limits, Person, Reply, Report, ReportSummary, Side, State } from "../../shared/types";

// A stand-in of the voc service for the browser tests: the routes the screens call on their way through a report
// sent, followed up, moved and answered, from memory as `docs/api.md` states them. The side the reader stands on is
// the test's to set (`side`), whatever role the dev relay names. It records every call it takes, so a test reads what
// was sent. `reset` puts the one seeded report back.

export const SENDER: Person = { user: "u-1", name: "Sender One" };
export const MAKER: Person = { user: "u-9", name: "Admin Kim" };
export const SEEDED_TITLE = "Save button does nothing";
export const MAKER_REPLY = "We are looking into it.";
export const CONTEXT: Context = { path: "/calendar/2030-05", consoleVersion: "1.4.0", browser: "Test Browser 1.0" };
// What one report may carry, as the service ships its settings.
const LIMITS: Limits = { maxFiles: 5, maxBytes: 10 * 1024 * 1024 };
const START = Date.UTC(2030, 4, 1, 1, 0);

interface Asked {
  method: string;
  path: string;
  /** The JSON body, or for a report sent its `report` part and its files' names. */
  body: unknown;
}

export interface StandIn {
  address: string;
  /** The side the reader stands on. */
  side: Side;
  asked: Asked[];
  /** Puts the seeded report back, the side a sender's. */
  reset: () => void;
  stop: () => void;
}

function json(value: unknown, status = 200): Response {
  return Response.json(value, { status });
}

export function standIn(): StandIn {
  const reports = new Map<string, Report>();
  let clock = START;

  const tick = (): number => (clock += 60_000);

  function store(kind: Kind, title: string, body: string, context: Context, attachments: Attachment[]): Report {
    const id = `r-${reports.size + 1}`;
    const at = tick();
    const report: Report = { id, kind, title, state: "received", sender: SENDER, company: null, sentAt: at, activityAt: at, unread: false, body, context, attachments, states: [{ state: "received", by: { ...SENDER, side: "sender" }, at }], replies: [] };

    reports.set(id, report);

    return report;
  }

  function reply(report: Report, side: "maker" | "sender", body: string): Reply {
    const at = tick();
    const written: Reply = { id: `p-${report.replies.length + 1}`, side, by: side === "maker" ? MAKER : SENDER, body, at };

    report.replies.push(written);
    report.activityAt = at;

    return written;
  }

  function reset(): void {
    service.side = "sender";
    reports.clear();
    clock = START;
    reply(store("bug", SEEDED_TITLE, "Press save.", CONTEXT, []), "maker", MAKER_REPLY);
  }

  const service: StandIn = { address: "", side: "sender", asked: [], reset, stop: () => undefined };

  const summary = ({ body: _body, context: _context, attachments: _attachments, states: _states, replies, ...rest }: Report): ReportSummary => ({ ...rest, replies: replies.length });

  async function answer(request: Request, path: string, entry: Asked): Promise<Response> {
    const method = request.method;

    if (path === "/me") return json({ user: service.side === "maker" ? MAKER.user : SENDER.user, side: service.side, limits: LIMITS });
    // An open stream that says nothing, as the service's does while nothing happens.
    if (path === "/events") return new Response(new ReadableStream({ start: (controller) => controller.enqueue(new TextEncoder().encode(": open\n\n")) }), { headers: { "content-type": "text/event-stream" } });
    if (path === "/companies") return json({ items: [], more: false });
    if (path === "/reports" && method === "GET") return json({ items: [...reports.values()].map(summary), more: false });

    if (path === "/reports" && method === "POST") {
      const form = await request.formData();
      const written = JSON.parse(String(form.get("report"))) as { kind: Kind; title: string; body: string; context: Context };
      const files = form.getAll("files") as File[];

      entry.body = { report: written, files: files.map((file) => file.name) };

      return json(store(written.kind, written.title, written.body, written.context, files.map((file, index) => ({ id: `a-${index + 1}`, name: file.name, type: file.type, size: file.size }))), 201);
    }

    const [, id, rest = ""] = /^\/reports\/([^/]+)(\/.*)?$/.exec(path) ?? [];
    const report = reports.get(id ?? "");

    if (report !== undefined) {
      if (rest === "" && method === "GET") return json(report);
      if (rest === "/seen" && method === "PUT") return new Response(null, { status: 204 });

      if (rest === "/replies" && method === "POST") {
        const { body } = (await request.json()) as { body: string };

        return json(reply(report, service.side === "maker" ? "maker" : "sender", body), 201);
      }

      if (rest === "/state" && method === "PUT") {
        const { state } = (await request.json()) as { state: State };
        const at = tick();

        report.state = state;
        report.states.push({ state, by: { ...MAKER, side: "maker" }, at });
        report.activityAt = at;

        return json(report);
      }
    }

    return json({ code: "not-found", error: "Not found." }, 404);
  }

  reset();

  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    idleTimeout: 0,
    async fetch(request) {
      const url = new URL(request.url);
      const type = request.headers.get("content-type") ?? "";
      const body = type.includes("application/json") ? ((await request.clone().json().catch(() => null)) as unknown) : null;
      const entry: Asked = { method: request.method, path: url.pathname, body };

      service.asked.push(entry);

      return answer(request, url.pathname, entry);
    }
  });

  service.address = `http://127.0.0.1:${server.port}`;
  service.stop = () => void server.stop(true);

  return service;
}
