/**
 * The state stream: Server-Sent Events of the state read. The first frame goes at once, then a frame each time the
 * state changes, read every 1 s, until the client goes or the server closes.
 */
import type { ServerResponse } from "node:http";
import { setTimeout as sleep } from "node:timers/promises";
import { readState } from "../store/state.ts";
import type { WorkflowsPort } from "../store/workflows.ts";

/** The time between two state reads. */
const READ_INTERVAL_MS = 1_000;

/**
 * Streams the state of `project`, or of every project, on `res`. The first read runs before the headers, so that its
 * error, such as an unknown project, gets a refusal. A frame goes only when the JSON of the state changes. A later read
 * that fails throws, and the caller ends the response. The reads stop when `res` closes, and nothing is written after.
 */
export async function streamState(
	res: ServerResponse,
	workflows: WorkflowsPort,
	project: string | undefined,
): Promise<void> {
	const abort = new AbortController();
	const { signal } = abort;

	res.once("close", () => abort.abort());

	let last = JSON.stringify(await readState(workflows, project));

	if (signal.aborted) return;

	res.writeHead(200, { "content-type": "text/event-stream; charset=utf-8", "cache-control": "no-store" });
	res.write(frameOf(last));

	while (await pause(signal)) {
		const json = JSON.stringify(await readState(workflows, project));

		if (signal.aborted) return;

		if (json !== last) res.write(frameOf(json));

		last = json;
	}
}

/** The event of the state `json`: one `data:` line, because JSON has no raw line break. */
function frameOf(json: string): string {
	return `data: ${json}\n\n`;
}

/** Waits for the next read, and tells whether the stream is still open: false when `signal` aborts first. */
async function pause(signal: AbortSignal): Promise<boolean> {
	try {
		await sleep(READ_INTERVAL_MS, undefined, { signal });

		return true;
	} catch (cause) {
		if (signal.aborted) return false;

		throw cause;
	}
}
