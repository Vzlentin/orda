/**
 * The request checks and the JSON replies of the server: the `Host` guard, the JSON body of a `POST` or a `PATCH`, and
 * the refusals and failures with their status codes.
 */
import type { IncomingMessage, ServerResponse } from "node:http";
import { isIP } from "node:net";
import type { Static, TSchema } from "typebox";
import { Value } from "typebox/value";
import { type Parley, schemaError } from "../parley/check.ts";
import type { Settings, Task } from "../store/schema.ts";
import type { State } from "../store/state.ts";
import type { Started } from "../store/tasks.ts";
import type { RunView } from "../store/workflows.ts";

/** The largest body of a `POST` or a `PATCH`. */
const MAX_BODY_BYTES = 1024 * 1024;

/**
 * A request that the server refuses, that a service behind it fails (502), or that the server cannot serve yet (503),
 * with the status of the reply.
 */
export class HttpError extends Error {
	readonly status: 400 | 403 | 404 | 413 | 415 | 502 | 503;

	constructor(status: HttpError["status"], message: string) {
		super(message);
		this.name = "HttpError";
		this.status = status;
	}
}

/** The JSON reply of a route, or of a refusal. */
export type Reply =
	| State
	| Task
	| Parley
	| { started: Started[] }
	| { settings: Record<string, Settings> }
	| RunView
	| { runId: string }
	| { error: string };

/**
 * Whether `host` is an IP address or `localhost`, which no DNS name of another site can be. It is the rule of
 * `isAddress` of harness inspect, which `@vzlentin/harness/inspect` does not export.
 */
export function isAddress(host: string): boolean {
	return host === "localhost" || isIP(host) !== 0;
}

/** Whether the `Host` header `header`, with or without a port, names an address, as `isAddress` tells. */
export function hostIsAddress(header: string | undefined): boolean {
	if (header === undefined) return false;

	const url = URL.parse(`http://${header}`);

	// The hostname of an IPv6 address keeps its brackets.
	return url !== null && isAddress(url.hostname.replace(/^\[(.*)\]$/, "$1"));
}

/**
 * The JSON body of `req`, checked with `schema`. It refuses a body that is not `application/json` (415), longer than 1
 * MiB (413), not valid JSON (400), or that `schema` refuses (400, with the first error). A longer body is read to its
 * end, so that the refusal can go on the connection.
 */
export async function readJson<T extends TSchema>(req: IncomingMessage, schema: T): Promise<Static<T>> {
	const type = req.headers["content-type"]?.split(";")[0]?.trim().toLowerCase();

	if (type !== "application/json") throw new HttpError(415, "Content-Type: expected application/json");

	const chunks: Buffer[] = [];
	let size = 0;

	for await (const chunk of req) {
		size += chunk.length;

		if (size <= MAX_BODY_BYTES) chunks.push(chunk);
	}

	if (size > MAX_BODY_BYTES) throw new HttpError(413, "body: longer than 1 MiB");

	let value: unknown;

	try {
		value = JSON.parse(Buffer.concat(chunks).toString("utf8"));
	} catch (cause) {
		if (!(cause instanceof SyntaxError)) throw cause;

		// V8 quotes the source in the message, with its line breaks.
		throw new HttpError(400, `body: not valid JSON: ${cause.message.replace(/\s+/g, " ")}`);
	}

	if (!Value.Check(schema, value)) throw new HttpError(400, schemaError(schema, Value.Errors(schema, value)));

	return value;
}

/** Replies `reply` as JSON with `status`. */
export function sendJson(res: ServerResponse, status: number, reply: Reply): void {
	res.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
	res.end(JSON.stringify(reply));
}
