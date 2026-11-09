import { existsSync } from "node:fs";
import { request } from "node:http";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { type OrdaServer, startServer } from "../src/server/server.ts";
import { Conflict } from "../src/store/database.ts";
import type { State } from "../src/store/state.ts";
import { FakeWorkflows, T0, tempRoot, UUID, useTempState } from "./store/helpers.ts";

useTempState();

const DEFAULTS = { autoDrain: false, inboxDecayDays: 7 };

const HOST_ERROR = { error: "Host: expected an IP address or localhost" };

let fake: FakeWorkflows;
let server: OrdaServer;

/** The URL of the server, which ends with `/`. */
let base = "";

/** The state reads of the project `orda`: each one lists its runs once. */
let reads = 0;

beforeEach(async () => {
	fake = new FakeWorkflows();
	reads = 0;

	fake.beforeRuns = async () => {
		reads += 1;
	};

	server = await startServer({ workflows: fake, start: false, hosts: ["127.0.0.1"], port: 0 });
	base = server.urls[0] ?? "";
});

// It runs before the hooks of `useTempState`, so no request reads the state after its folder is gone.
afterEach(async () => {
	await server.close();
});

/** The status and the JSON reply of `method path`, with `body` as `type` when it is given. */
async function call(method: string, path: string, body?: string, type = "application/json") {
	const init = body === undefined ? { method } : { method, body, headers: { "content-type": type } };
	const response = await fetch(new URL(path, base), init);

	return { status: response.status, json: JSON.parse(await response.text()) };
}

/** Creates the task `title` of `project` with `POST /api/tasks`, and gives its ID. */
async function add(title: string, project = "orda", body = ""): Promise<string> {
	const { status, json } = await call("POST", "/api/tasks", JSON.stringify({ project, title, body }));

	expect(status).toBe(201);

	return json.id;
}

/** The status and the body text of `GET path` with the `Host` header `host`, which `fetch` does not let a caller set. */
function getWithHost(path: string, host: string) {
	const url = new URL(base);

	return new Promise<{ status: number | undefined; body: string }>((resolve, reject) => {
		const req = request({ hostname: url.hostname, port: url.port, path, headers: { host } }, (res) => {
			let body = "";

			res.setEncoding("utf8");
			res.on("data", (chunk) => {
				body += chunk;
			});
			res.on("end", () => resolve({ status: res.statusCode, body }));
		});

		req.once("error", reject);
		req.end();
	});
}

/** The frames of an open state stream as they come, the end of its body, and the abort of its request. */
async function openStream(query: string) {
	const abort = new AbortController();
	const response = await fetch(new URL(`/api/state/stream${query}`, base), { signal: abort.signal });
	const { body } = response;
	const frames: State[] = [];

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

describe("the server", () => {
	test("listens on each address with the same free port", async () => {
		const both = await startServer({ workflows: fake, start: false, hosts: ["127.0.0.1", "::1"], port: 0 });

		try {
			const [v4 = "", v6 = ""] = both.urls;

			expect(v4).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/$/);
			expect(v6).toBe(v4.replace("127.0.0.1", "[::1]"));

			for (const url of both.urls) expect((await fetch(new URL("api/state", url))).status).toBe(200);
		} finally {
			await both.close();
		}
	});

	test.each(["/api/state", "/api/inspect/projects", "/assets/inspect.js"])(
		"a Host header that is not an address gets 403 on %s",
		async (path) => {
			const refused = { status: 403, body: JSON.stringify(HOST_ERROR) };

			expect(await getWithHost(path, "evil.example")).toEqual(refused);
			expect(await getWithHost(path, `evil.example:${new URL(base).port}`)).toEqual(refused);
		},
	);

	test.each(["/api/state", "/api/inspect/projects"])("an address in the Host header passes on %s", async (path) => {
		const { port } = new URL(base);

		for (const host of [`127.0.0.1:${port}`, `localhost:${port}`, "localhost", `[::1]:${port}`]) {
			expect((await getWithHost(path, host)).status).toBe(200);
		}
	});

	test("serves the inspect script, and a 404 JSON reply for another path", async () => {
		const script = await fetch(new URL("/assets/inspect.js", base));

		expect(script.status).toBe(200);
		expect(script.headers.get("content-type")).toBe("text/javascript; charset=utf-8");
		expect(await script.text()).toContain("export function mountInspect(");

		for (const [method, path] of [
			["GET", "/nothing"],
			["GET", "/api/tasks"],
			["GET", "/api/tasks/orda/x"],
			["DELETE", "/api/settings"],
		] as const) {
			expect(await call(method, path)).toEqual({ status: 404, json: { error: `not found: ${method} ${path}` } });
		}
	});
});

describe("the body checks", () => {
	const TYPE_ERROR = "Content-Type: expected application/json";
	const MIB = 1024 * 1024;

	test.each([
		["a text/plain POST", 415, TYPE_ERROR, "POST", "/api/tasks", '{"project":"orda","title":"x"}', "text/plain"],
		["a text/plain PATCH", 415, TYPE_ERROR, "PATCH", "/api/settings", '{"autoDrain":true}', "text/plain"],
		[
			"a body over 1 MiB",
			413,
			"body: longer than 1 MiB",
			"POST",
			"/api/tasks",
			JSON.stringify({ project: "orda", title: "x".repeat(MIB) }),
		],
		[
			"a body that is not JSON",
			400,
			expect.stringMatching(/^body: not valid JSON: [^\n]+$/),
			"POST",
			"/api/tasks",
			"{",
		],
		[
			"an unknown key",
			400,
			"x: unknown key, expected one of project, title, body",
			"POST",
			"/api/tasks",
			'{"project":"orda","title":"x","x":1}',
		],
		["a blank title", 400, 'title: must match pattern "\\S"', "POST", "/api/tasks", '{"project":"orda","title":" "}'],
		["a task with no project", 400, "project: missing, expected a value", "POST", "/api/tasks", '{"title":"x"}'],
		["a body that is not an object", 400, "must be object", "POST", "/api/tasks", "null"],
		[
			"an unknown stage",
			400,
			"stage: must be equal to one of the allowed values",
			"PATCH",
			"/api/tasks/orda/x",
			'{"stage":"later"}',
		],
		[
			"a decay over 365 days",
			400,
			"inboxDecayDays: must be <= 365",
			"PATCH",
			"/api/settings",
			'{"inboxDecayDays":400}',
		],
		[
			"an unknown settings key",
			400,
			"x: unknown key, expected one of project, autoDrain, inboxDecayDays",
			"PATCH",
			"/api/settings",
			'{"project":"orda","x":1}',
		],
	])("%s gets %i, and changes nothing", async (_, status, error, method, path, body, type = "application/json") => {
		expect(await call(method, path, body, type)).toEqual({ status, json: { error } });
		expect((await call("GET", "/api/state")).json).toEqual(
			expect.objectContaining({ tasks: [], settings: { main: DEFAULTS, orda: DEFAULTS } }),
		);
	});
});

describe("the routes", () => {
	test("POST /api/tasks creates a todo task by the user, which both state reads show with its project", async () => {
		const { status, json } = await call(
			"POST",
			"/api/tasks",
			JSON.stringify({ project: "orda", title: "Fix the tab bar", body: "The tabs overlap." }),
			"application/json; charset=utf-8",
		);

		expect(status).toBe(201);
		expect(json).toEqual({
			id: expect.stringMatching(UUID),
			title: "Fix the tab bar",
			body: "The tabs overlap.",
			stage: "inbox",
			reason: "todo",
			parked: null,
			origin: "user",
			parleySlug: null,
			runId: null,
			runStatus: null,
			branch: null,
			head: null,
			createdAt: T0,
			updatedAt: T0,
		});

		const task = { ...json, project: "orda", parley: null, run: null, merge: null };

		expect(await call("GET", "/api/state?project=orda")).toEqual({
			status: 200,
			json: { projects: ["orda"], tasks: [task], settings: { orda: DEFAULTS }, warnings: [] },
		});
		expect(await call("GET", "/api/state")).toEqual({
			status: 200,
			json: { projects: ["main", "orda"], tasks: [task], settings: { main: DEFAULTS, orda: DEFAULTS }, warnings: [] },
		});
	});

	test("POST /api/tasks with no body gives the task an empty body", async () => {
		const { status, json } = await call("POST", "/api/tasks", JSON.stringify({ project: "main", title: "x" }));

		expect({ status, body: json.body, origin: json.origin }).toEqual({ status: 201, body: "", origin: "user" });
	});

	test("PATCH /api/tasks/<project>/<id> edits the task, moves it, and gives it unchanged for {}", async () => {
		const id = await add("Fix the tab bar");
		const path = `/api/tasks/orda/${id}`;

		vi.setSystemTime(T0 + 1);

		const edited = await call("PATCH", path, JSON.stringify({ title: "Fix the tabs", body: "Both bars." }));

		expect(edited).toEqual({
			status: 200,
			json: expect.objectContaining({
				id,
				title: "Fix the tabs",
				body: "Both bars.",
				stage: "inbox",
				updatedAt: T0 + 1,
			}),
		});

		vi.setSystemTime(T0 + 2);

		const moved = await call("PATCH", path, JSON.stringify({ stage: "backlog" }));

		expect(moved).toEqual({
			status: 200,
			json: { ...edited.json, stage: "backlog", reason: null, parked: "move", updatedAt: T0 + 2 },
		});

		vi.setSystemTime(T0 + 3);

		expect(await call("PATCH", path, "{}")).toEqual(moved);
	});

	test("a PATCH to ready with auto-drain edits the task first, then starts its run", async () => {
		const id = await add("Fix the tab bar", "orda", "The tabs overlap.");

		expect(await call("PATCH", "/api/settings", JSON.stringify({ project: "orda", autoDrain: true }))).toEqual({
			status: 200,
			json: { settings: { orda: { autoDrain: true, inboxDecayDays: 7 } } },
		});

		const { status, json } = await call(
			"PATCH",
			`/api/tasks/orda/${id}`,
			JSON.stringify({ title: "Ship it", stage: "ready" }),
		);

		expect({ status, stage: json.stage, runId: json.runId }).toEqual({
			status: 200,
			stage: "running",
			runId: "started-1",
		});
		expect(fake.starts).toEqual([{ project: "orda", item: "Ship it\n\nThe tabs overlap." }]);
	});

	test.each([
		["a Conflict", 409, new Conflict("orda: the run cannot start"), "orda: the run cannot start"],
		["an Error", 500, new Error("workflows ship: no outcome"), "workflows ship: no outcome"],
		["a multi-line Error", 500, new Error("workflows ship: failed\n  line two\n"), "workflows ship: failed line two"],
	])("a start that throws %s gives %i, and the task stays in ready", async (_, status, error, line) => {
		const id = await add("Fix the tab bar");

		await call("PATCH", "/api/settings", JSON.stringify({ project: "orda", autoDrain: true }));

		fake.beforeStart = async () => {
			throw error;
		};

		expect(await call("PATCH", `/api/tasks/orda/${id}`, JSON.stringify({ stage: "ready" }))).toEqual({
			status,
			json: { error: line },
		});
		expect((await call("GET", "/api/state?project=orda")).json.tasks).toEqual([
			expect.objectContaining({ id, stage: "ready" }),
		]);
	});

	test.each([
		["GET", "/api/state?project=nope", undefined, '"nope": no such harness project'],
		["GET", "/api/state?project=", undefined, '"": no such harness project'],
		["GET", "/api/state/stream?project=nope", undefined, '"nope": no such harness project'],
		["POST", "/api/tasks", '{"project":"nope","title":"x"}', '"nope": no such harness project'],
		["PATCH", "/api/tasks/nope/x", '{"stage":"done"}', '"nope": no such harness project'],
		["PATCH", "/api/tasks/orda/nope", '{"stage":"done"}', 'orda: no task "nope"'],
		["PATCH", "/api/settings", '{"project":"nope","autoDrain":true}', '"nope": no such harness project'],
	])("%s %s gets 404 with the store error, and makes no folder", async (method, path, body, error) => {
		expect(await call(method, path, body)).toEqual({ status: 404, json: { error } });
		expect(existsSync(join(tempRoot(), "state", "harness", "nope"))).toBe(false);
	});

	test("PATCH /api/settings sets the given project, or every project without one", async () => {
		expect(await call("PATCH", "/api/settings", JSON.stringify({ project: "orda", inboxDecayDays: 3 }))).toEqual({
			status: 200,
			json: { settings: { orda: { autoDrain: false, inboxDecayDays: 3 } } },
		});
		expect(await call("PATCH", "/api/settings", JSON.stringify({ autoDrain: true }))).toEqual({
			status: 200,
			json: {
				settings: { main: { autoDrain: true, inboxDecayDays: 7 }, orda: { autoDrain: true, inboxDecayDays: 3 } },
			},
		});
		expect((await call("GET", "/api/state")).json.settings).toEqual({
			main: { autoDrain: true, inboxDecayDays: 7 },
			orda: { autoDrain: true, inboxDecayDays: 3 },
		});
	});
});

describe("the state stream", () => {
	test("sends the state at once, then a frame only when the state changes", async () => {
		const stream = await openStream("?project=orda");

		try {
			expect(stream.response.status).toBe(200);
			expect(stream.response.headers.get("content-type")).toBe("text/event-stream; charset=utf-8");

			await vi.waitFor(() => expect(stream.frames).toHaveLength(1));

			expect(stream.frames[0]).toEqual({ projects: ["orda"], tasks: [], settings: { orda: DEFAULTS }, warnings: [] });

			await vi.waitFor(() => expect(reads).toBeGreaterThanOrEqual(3), { timeout: 3_000 });

			expect(stream.frames).toHaveLength(1);

			const id = await add("Fix the tab bar");

			await vi.waitFor(() => expect(stream.frames).toHaveLength(2), { timeout: 3_000 });

			expect(stream.frames[1]?.tasks).toEqual([expect.objectContaining({ id, project: "orda" })]);
		} finally {
			stream.close();
		}
	});

	test("stops its reads when the client goes", async () => {
		const stream = await openStream("?project=orda");

		await vi.waitFor(() => expect(stream.frames).toHaveLength(1));
		stream.close();
		await stream.ended;
		await sleep(100);

		const count = reads;

		await sleep(1_200);

		expect(reads).toBe(count);
	});

	test("ends with its reads when the server closes", async () => {
		const stream = await openStream("");

		await vi.waitFor(() => expect(stream.frames).toHaveLength(1));
		await server.close();
		await stream.ended;

		const count = reads;

		await sleep(1_200);

		expect(reads).toBe(count);
	});
});
