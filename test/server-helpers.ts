/**
 * The server of the server tests. A test file calls `useServer()` at its top level, so that each of its tests gets a
 * temporary state, a fake of the workflows and of the agent, and a server on a free port of `127.0.0.1`.
 */
import { afterEach, beforeEach, expect } from "vite-plus/test";
import type { AgentSender } from "../src/server/agent.ts";
import { type OrdaServer, startServer } from "../src/server/server.ts";
import { FakeWorkflows, listed, SHIPPED, useTempState } from "./store/helpers.ts";

/** An agent sender that records each send, then runs `beforeSend`, whose throw fails the send. */
export class FakeAgent implements AgentSender {
	/** The sends, in order, each with its project and its message. */
	readonly sent: { project: string; message: string }[] = [];

	/** Runs in each send, after the send is recorded. A throw fails the send. */
	beforeSend = async (): Promise<void> => {};

	async send(project: string, message: string): Promise<void> {
		this.sent.push({ project, message });
		await this.beforeSend();
	}
}

export let fake: FakeWorkflows;
export let agent: FakeAgent;
export let server: OrdaServer;

/** The URL of the server, which ends with `/`. */
export let base = "";

/** The state reads of the project `orda`: each one lists its runs once. */
export let reads = 0;

/** Gives each test of the file a temporary state and its own server. */
export function useServer(): void {
	useTempState();

	beforeEach(async () => {
		fake = new FakeWorkflows();
		agent = new FakeAgent();
		reads = 0;

		fake.beforeRuns = async () => {
			reads += 1;
		};

		server = await startServer({ workflows: fake, agent, start: false, hosts: ["127.0.0.1"], port: 0 });
		base = server.urls[0] ?? "";
	});

	// It runs before the hooks of `useTempState`, so no request reads the state after its folder is gone.
	afterEach(async () => {
		await server.close();
	});
}

/** The status and the JSON reply of `method path`, with `body` as `type` when it is given. */
export async function call(method: string, path: string, body?: string, type = "application/json") {
	const init = body === undefined ? { method } : { method, body, headers: { "content-type": type } };
	const response = await fetch(new URL(path, base), init);

	return { status: response.status, json: JSON.parse(await response.text()) };
}

/** Creates the task `title` of `project` with `POST /api/tasks`, and gives its ID. */
export async function add(title: string, project = "orda", body = ""): Promise<string> {
	const { status, json } = await call("POST", "/api/tasks", JSON.stringify({ project, title, body }));

	expect(status).toBe(201);

	return json.id;
}

/** Creates the task `title` of `project`, moves it to `ready`, and gives its ID. */
export async function addReady(title: string, project = "orda"): Promise<string> {
	const id = await add(title, project);

	expect((await call("PATCH", `/api/tasks/${project}/${id}`, JSON.stringify({ stage: "ready" }))).status).toBe(200);

	return id;
}

/**
 * The ID of the to-merge task of the done run `run-1` of `orda`, whose result has the branch `ship/tab-bar` of
 * `repository`. A state read syncs the run into the task.
 */
export async function toMerge(repository: string): Promise<string> {
	fake.runs.set("orda", [{ ...listed("run-1", "done"), repository }]);
	fake.results.set("run-1", SHIPPED);

	const { json } = await call("GET", "/api/state?project=orda");

	expect(json.tasks).toEqual([expect.objectContaining({ runId: "run-1", stage: "inbox", reason: "to-merge" })]);

	return json.tasks[0].id;
}

/** The frames of the open stream of `path` as they come, the end of its body, and the abort of its request. */
export async function openStream<T>(path: string) {
	const abort = new AbortController();
	const response = await fetch(new URL(path, base), { signal: abort.signal });
	const { body } = response;
	const frames: T[] = [];

	if (body === null) throw new Error("no body");

	const ended = (async () => {
		const decoder = new TextDecoder();
		let buffer = "";

		try {
			for await (const chunk of body) {
				buffer += decoder.decode(chunk, { stream: true });

				for (let end = buffer.indexOf("\n\n"); end !== -1; end = buffer.indexOf("\n\n")) {
					frames.push(JSON.parse(buffer.slice("data: ".length, end)));
					buffer = buffer.slice(end + 2);
				}
			}
		} catch {
			// An abort or a closed server ends the body with an error.
		}
	})();

	return { response, frames, ended, close: () => abort.abort() };
}
