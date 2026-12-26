import { lenientStreamReading, useRelayStream } from "bmo-ui/app/domain/relay-stream";

import type { StreamReading } from "bmo-ui/app/domain/relay-stream";

// The voc service's event stream as a screen reads it (`docs/api.md`, 「Events the voc unit publishes」), through the
// console's relay. The browser resumes it after the last event it read; where the service no longer keeps events
// since then it refuses the stream, and the screen opens it afresh and reads what it shows again. An event reaches
// the maker always and a sender for their own reports alone, so what is heard is the reader's to read.

export const STREAM_KINDS = ["report.received", "report.answered", "report.followed", "report.changed"] as const;

export type StreamKind = (typeof STREAM_KINDS)[number];

export interface VocStreamEvent {
  kind: StreamKind;
  data: { reportId?: string; sender?: string; title?: string; kind?: string; state?: string };
}

/** Calls `onEvent` with each event while the screen holding it stands, and `onReset` each time it is opened afresh. */
export function useVocStream(service: string, onEvent: (event: VocStreamEvent) => void, onReset: () => void): void {
  const read = lenientStreamReading as StreamReading<VocStreamEvent>;
  // An event that does not read, or that the screen cannot take, is passed over; the next one says where things stand.
  const heard = (event: VocStreamEvent): void => {
    try {
      onEvent(event);
    } catch {
      // Passed over.
    }
  };

  useRelayStream(service, { path: "/events", kinds: STREAM_KINDS, read, onEvent: heard, onReset });
}
