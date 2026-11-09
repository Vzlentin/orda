/**
 * The calls of the page to the Orda routes. A reply is the JSON of a `2xx`, or the error line of a failure: the checked
 * `{ error }` of the reply, else `<METHOD> <path>: <status>`, else the message of the network error.
 */
import { Type } from "typebox";
import { Value } from "typebox/value";
import { Task } from "../../src/store/schema.ts";
import type { AutoDrainBody, QueueBody } from "./filter.ts";
import type { AnswerBody } from "./parley.ts";
import type { EmptyBody, ResumeBody } from "./run.ts";
import type { CaptureBody, ShipQueueBody, TaskPatchBody } from "./tasks.ts";

const ErrorReply = Type.Object({ error: Type.String() });

/** The body of a route that the page calls. */
export type RouteBody =
	| CaptureBody
	| TaskPatchBody
	| ShipQueueBody
	| QueueBody
	| AutoDrainBody
	| AnswerBody
	| ResumeBody
	| EmptyBody;

export type Reply = { ok: true; json: unknown } | { ok: false; error: string };

/** Sends `body` as JSON with `method` to `path`. */
export async function send(method: string, path: string, body: RouteBody): Promise<Reply> {
	let response: Response;
	let text: string;

	try {
		response = await fetch(path, {
			method,
			headers: { "content-type": "application/json" },
			body: JSON.stringify(body),
		});
		text = await response.text();
	} catch (error) {
		return { ok: false, error: error instanceof Error ? error.message : String(error) };
	}

	let json: unknown;

	try {
		json = JSON.parse(text);
	} catch {
		json = undefined;
	}

	if (response.ok) return { ok: true, json };

	return { ok: false, error: Value.Check(ErrorReply, json) ? json.error : `${method} ${path}: ${response.status}` };
}

/** The task of a task route reply, or an error line when the reply is not a task. */
export function taskOf(reply: Reply, path: string): { ok: true; task: Task } | { ok: false; error: string } {
	if (!reply.ok) return reply;

	return Value.Check(Task, reply.json) ? { ok: true, task: reply.json } : { ok: false, error: `${path}: not a task` };
}
