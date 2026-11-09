import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { request } from "node:http";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { afterEach, beforeEach, describe, expect, test, vi } from "vite-plus/test";
import type { Decision, Parley } from "../src/parley/check.ts";
import { parleyDir, readParley, writeParley } from "../src/parley/files.ts";
import type { AgentSender } from "../src/server/agent.ts";
import { type OrdaServer, startServer } from "../src/server/server.ts";
import { Conflict } from "../src/store/database.ts";
import type { State } from "../src/store/state.ts";
import { createTask } from "../src/store/tasks.ts";
import { RunNotFound, type RunView } from "../src/store/workflows.ts";
import {
	commit,
	FakeWorkflows,
	gitIn,
	listed,
	open,
	repositoryOf,
	SHIPPED,
	T0,
	tempRoot,
	UUID,
	useTempState,
} from "./store/helpers.ts";

useTempState();

const DEFAULTS = { autoDrain: false, inboxDecayDays: 7 };

const HOST_ERROR = { error: "Host: expected an IP address or localhost" };

/** An agent sender that records each send, then runs `beforeSend`, whose throw fails the send. */
class FakeAgent implements AgentSender {
	/** The sends, in order, each with its project and its message. */
	readonly sent: { project: string; message: string }[] = [];

	/** Runs in each send, after the send is recorded. A throw fails the send. */
	beforeSend = async (): Promise<void> => {};

	async send(project: string, message: string): Promise<void> {
		this.sent.push({ project, message });
		await this.beforeSend();
	}
}

let fake: FakeWorkflows;
let agent: FakeAgent;
let server: OrdaServer;

/** The URL of the server, which ends with `/`. */
let base = "";

/** The state reads of the project `orda`: each one lists its runs once. */
let reads = 0;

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

/** Creates the task `title` of `project`, moves it to `ready`, and gives its ID. */
async function addReady(title: string, project = "orda"): Promise<string> {
	const id = await add(title, project);

	expect((await call("PATCH", `/api/tasks/${project}/${id}`, JSON.stringify({ stage: "ready" }))).status).toBe(200);

	return id;
}

/** The decision `n` with the title `title`, two options and the plan `a`, with no answer. */
function decision(n: number, title: string): Decision {
	return {
		n,
		title,
		kind: "your call",
		options: [
			{ key: "a", label: "the first way" },
			{ key: "b", label: "the second way" },
		],
		plan: "a",
	};
}

/** An open parley with three decisions, of which only decision 2 has an answer. */
const PARLEY: Parley = {
	slug: "orda-mobile",
	status: "open",
	title: "The orda-mobile parley",
	goal: "Decide the phone layout.",
	design_sense: "one pane at a time",
	decisions: [decision(1, "First tab"), { ...decision(2, "Park gesture"), answer: "b" }, decision(3, "Inbox order")],
};

/** The file of the parley of `PARLEY`. */
function parleyFile(): string {
	return join(parleyDir(), `${PARLEY.slug}.json`);
}

/**
 * The ID of the to-merge task of the done run `run-1` of `orda`, whose result has the branch `ship/tab-bar` of
 * `repository`. A state read syncs the run into the task.
 */
async function toMerge(repository: string): Promise<string> {
	fake.runs.set("orda", [{ ...listed("run-1", "done"), repository }]);
	fake.results.set("run-1", SHIPPED);

	const { json } = await call("GET", "/api/state?project=orda");

	expect(json.tasks).toEqual([expect.objectContaining({ runId: "run-1", stage: "inbox", reason: "to-merge" })]);

	return json.tasks[0].id;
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

/** The frames of the open stream of `path` as they come, the end of its body, and the abort of its request. */
async function openStream<T>(path: string) {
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

describe("the server", () => {
	test("listens on each address with the same free port", async () => {
		const both = await startServer({ workflows: fake, agent, start: false, hosts: ["127.0.0.1", "::1"], port: 0 });

		try {
			const [v4 = "", v6 = ""] = both.urls;

			expect(v4).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/$/);
			expect(v6).toBe(v4.replace("127.0.0.1", "[::1]"));

			for (const url of both.urls) expect((await fetch(new URL("api/state", url))).status).toBe(200);
		} finally {
			await both.close();
		}
	});

	test.each(["/", "/api/state", "/api/inspect/projects", "/assets/inspect.js"])(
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

		for (const [method, path, pathname] of [
			["GET", "/nothing", "/nothing"],
			["GET", "/api/tasks", "/api/tasks"],
			["GET", "/api/tasks/orda/x", "/api/tasks/orda/x"],
			["DELETE", "/api/settings", "/api/settings"],
			["POST", "/", "/"],
			["GET", "/index.html.map", "/index.html.map"],
			["GET", "/assets/missing.js", "/assets/missing.js"],
			["GET", "/assets", "/assets"],
			["GET", "/../package.json", "/package.json"],
			["GET", "/assets/%2e%2e/%2e%2e/package.json", "/package.json"],
		] as const) {
			expect(await call(method, path)).toEqual({ status: 404, json: { error: `not found: ${method} ${pathname}` } });
		}
	});
});

describe("the page", () => {
	test("serves the built page, its bundle and its stylesheets", async () => {
		const page = await fetch(new URL("/", base));

		expect(page.status).toBe(200);
		expect(page.headers.get("content-type")).toBe("text/html; charset=utf-8");

		const html = await page.text();

		const links = [...html.matchAll(/<(?:script|link rel="stylesheet")[^>]* (?:src|href)="([^"]+)"/g)].map(
			(match) => match[1] ?? "",
		);

		expect(links).toContain("/assets/inspect.css");
		expect(links).toContainEqual(expect.stringMatching(/^\/assets\/index-[\w-]+\.js$/));
		expect(links).toContainEqual(expect.stringMatching(/^\/assets\/index-[\w-]+\.css$/));

		for (const link of links) {
			const asset = await fetch(new URL(link, base));
			const type = link.endsWith(".js") ? "text/javascript; charset=utf-8" : "text/css; charset=utf-8";

			expect({ link, status: asset.status, type: asset.headers.get("content-type") }).toEqual({
				link,
				status: 200,
				type,
			});

			if (/^\/assets\/index-[\w-]+\.js$/.test(link)) expect(await asset.text()).toContain("/assets/inspect.js");
		}
	});

	test("replies 503 on GET / when the page is not built", async () => {
		const unbuilt = await startServer({
			workflows: fake,
			agent,
			start: false,
			hosts: ["127.0.0.1"],
			port: 0,
			webDir: join(tempRoot(), "missing-web"),
		});

		try {
			const response = await fetch(new URL("/", unbuilt.urls[0]));
			const reply = JSON.parse(await response.text());

			expect(response.status).toBe(503);
			expect(reply.error).toMatch(/missing-web.*run npm run build$/);
		} finally {
			await unbuilt.close();
		}
	});
});

describe("the body checks", () => {
	const TYPE_ERROR = "Content-Type: expected application/json";
	const MIB = 1024 * 1024;

	test.each([
		["a text/plain POST", 415, TYPE_ERROR, "POST", "/api/tasks", '{"project":"orda","title":"x"}', "text/plain"],
		["a text/plain PATCH", 415, TYPE_ERROR, "PATCH", "/api/settings", '{"autoDrain":true}', "text/plain"],
		["a text/plain merge", 415, TYPE_ERROR, "POST", "/api/tasks/orda/x/merge", "{}", "text/plain"],
		["a text/plain stop", 415, TYPE_ERROR, "POST", "/api/runs/run-1/stop", "{}", "text/plain"],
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
		[
			"an unknown resume key",
			400,
			"x: unknown key, expected one of answer",
			"POST",
			"/api/runs/run-1/resume",
			'{"x":1}',
		],
	])("%s gets %i, and changes nothing", async (_, status, error, method, path, body, type = "application/json") => {
		expect(await call(method, path, body, type)).toEqual({ status, json: { error } });
		expect((await call("GET", "/api/state")).json).toEqual(
			expect.objectContaining({ tasks: [], settings: { main: DEFAULTS, orda: DEFAULTS } }),
		);
		expect([...fake.stops, ...fake.resumes]).toEqual([]);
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
		["POST", "/api/tasks/nope/x/merge", "{}", '"nope": no such harness project'],
		["POST", "/api/tasks/orda/nope/merge", "{}", 'orda: no task "nope"'],
		["POST", "/api/queue/run", '{"project":"nope"}', '"nope": no such harness project'],
		["POST", "/api/queue/run", '{"project":"orda","taskIds":["nope"]}', 'orda: no task "nope"'],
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

describe("the parley answers", () => {
	const PATH = `/api/parleys/${PARLEY.slug}/answer`;
	const OWN = { n: 3, answer: "own", label: "inbox first", words: ["keep the inbox", "first"] };

	test.each([
		["main", "no task links the parley", undefined],
		["orda", "a task of orda links the parley", "orda"],
	])("answers go to the file, then their line goes to %s when %s", async (owner, _, link) => {
		writeParley(PARLEY);

		if (link !== undefined) {
			createTask(open(link), {
				title: PARLEY.title,
				origin: "parley",
				place: { stage: "inbox", reason: "parley" },
				parleySlug: PARLEY.slug,
			});
		}

		const reply = await call("POST", PATH, JSON.stringify({ answers: [{ n: 1, answer: "a" }, OWN] }));

		expect(reply).toEqual({ status: 200, json: readParley(PARLEY.slug) });
		expect(reply.json).toStrictEqual({
			...PARLEY,
			decisions: [
				{ ...decision(1, "First tab"), answer: "a" },
				{ ...decision(2, "Park gesture"), answer: "b" },
				{ ...decision(3, "Inbox order"), ...OWN },
			],
		});
		expect(agent.sent).toEqual([{ project: owner, message: '[orda-mobile] 1a 3:"keep the inbox first"' }]);
	});

	test.each([
		["a bad slug", 400, "Bad_Slug", [{ n: 1, answer: "a" }], '"Bad_Slug": expected lowercase words with hyphens'],
		[
			"a missing parley",
			404,
			"nope",
			[{ n: 1, answer: "a" }],
			expect.stringMatching(/^\/\S+\/state\/parley\/nope\.json: no such parley$/),
		],
		["no answer", 400, PARLEY.slug, [], "answers: must not have fewer than 1 items"],
		[
			"an unknown decision",
			400,
			PARLEY.slug,
			[{ n: 9, answer: "a" }],
			"orda-mobile: answers[0].n: expected the number of a decision (1, 2, 3)",
		],
		[
			"a decision twice",
			400,
			PARLEY.slug,
			[
				{ n: 1, answer: "a" },
				{ n: 1, answer: "b" },
			],
			"orda-mobile: answers[1].n: expected a number that no other update has, 1 is taken",
		],
		[
			"an unknown option",
			400,
			PARLEY.slug,
			[{ n: 1, answer: "z" }],
			"orda-mobile: decisions[0].answer: expected own or a key of its options (a, b)",
		],
		[
			"an own answer with no label",
			400,
			PARLEY.slug,
			[{ n: 1, answer: "own" }],
			"orda-mobile: decisions[0].label: expected a label, as the answer is own",
		],
		[
			"an unknown answer key",
			400,
			PARLEY.slug,
			[{ n: 1, answer: "a", x: 1 }],
			"answers[0].x: unknown key, expected one of n, answer, label, words",
		],
	])("%s gets %i, the file does not change, and nothing is sent", async (_, status, slug, answers, error) => {
		writeParley(PARLEY);

		const before = readFileSync(parleyFile(), "utf8");

		expect(await call("POST", `/api/parleys/${slug}/answer`, JSON.stringify({ answers }))).toEqual({
			status,
			json: { error },
		});
		expect(readFileSync(parleyFile(), "utf8")).toBe(before);
		expect(agent.sent).toEqual([]);
	});

	test("a parley file that is not valid JSON gets 500, does not change, and nothing is sent", async () => {
		writeParley(PARLEY);
		writeFileSync(parleyFile(), "{");

		const { status, json } = await call("POST", PATH, JSON.stringify({ answers: [{ n: 1, answer: "a" }] }));

		expect(status).toBe(500);
		expect(json.error.startsWith(`${parleyFile()}: not valid JSON: `)).toBe(true);
		expect(readFileSync(parleyFile(), "utf8")).toBe("{");
		expect(agent.sent).toEqual([]);
	});

	test("a send that fails gets 502 with one line, and the file keeps the answers", async () => {
		writeParley(PARLEY);

		agent.beforeSend = async () => {
			throw new Error("harness: the host refused\n  the input\n");
		};

		expect(await call("POST", PATH, JSON.stringify({ answers: [{ n: 1, answer: "a" }] }))).toEqual({
			status: 502,
			json: { error: "harness: the host refused the input" },
		});
		expect(readParley(PARLEY.slug).decisions[0]).toEqual({ ...decision(1, "First tab"), answer: "a" });
		expect(agent.sent).toEqual([{ project: "main", message: "[orda-mobile] 1a" }]);
	});
});

describe("the queue run", () => {
	test("a project with taskIds starts these tasks", async () => {
		const id = await addReady("Fix the tab bar");

		await addReady("Fix the list");

		expect(await call("POST", "/api/queue/run", JSON.stringify({ project: "orda", taskIds: [id] }))).toEqual({
			status: 200,
			json: { started: [{ project: "orda", taskId: id, runId: "started-1" }] },
		});
		expect(fake.starts).toEqual([{ project: "orda", item: "Fix the tab bar" }]);
	});

	test("no project drains every project, main first", async () => {
		const inOrda = await addReady("Fix the tab bar");
		const inMain = await addReady("Fix the docs", "main");

		expect(await call("POST", "/api/queue/run", "{}")).toEqual({
			status: 200,
			json: {
				started: [
					{ project: "main", taskId: inMain, runId: "started-1" },
					{ project: "orda", taskId: inOrda, runId: "started-2" },
				],
			},
		});
	});

	test("taskIds with no project gets 400, and nothing starts", async () => {
		const id = await addReady("Fix the tab bar");

		expect(await call("POST", "/api/queue/run", JSON.stringify({ taskIds: [id] }))).toEqual({
			status: 400,
			json: { error: "taskIds: expected only with a project" },
		});
		expect(fake.starts).toEqual([]);
	});

	test("a task that is not in ready gets 409, and nothing starts", async () => {
		const id = await addReady("Fix the tab bar");
		const inbox = await add("Fix the list");

		expect(await call("POST", "/api/queue/run", JSON.stringify({ project: "orda", taskIds: [id, inbox] }))).toEqual({
			status: 409,
			json: { error: `drain: orda: task ${JSON.stringify(inbox)} is in inbox, not in ready` },
		});
		expect(fake.starts).toEqual([]);
	});
});

describe("the merge", () => {
	test("a merge fast-forwards main, prunes the run, and gives the task in done", async () => {
		const repository = repositoryOf();
		const id = await toMerge(repository);
		const { status, json } = await call("POST", `/api/tasks/orda/${id}/merge`, "{}");

		expect({ status, id: json.id, stage: json.stage, reason: json.reason }).toEqual({
			status: 200,
			id,
			stage: "done",
			reason: null,
		});
		expect(gitIn(repository, "rev-parse", "main")).toBe(gitIn(repository, "rev-parse", "ship/tab-bar"));
		expect(fake.prunes).toEqual([{ project: "orda", runId: "run-1", repository }]);
	});

	test("a branch that is not a fast-forward gets 409 with the Git message, and the task stays to-merge", async () => {
		const repository = repositoryOf();

		commit(repository, "other.md");

		const id = await toMerge(repository);
		const main = gitIn(repository, "rev-parse", "main");

		expect(await call("POST", `/api/tasks/orda/${id}/merge`, "{}")).toEqual({
			status: 409,
			json: { error: "git merge --ff-only ship/tab-bar: fatal: Not possible to fast-forward, aborting." },
		});
		expect((await call("GET", "/api/state?project=orda")).json.tasks).toEqual([
			expect.objectContaining({ id, stage: "inbox", reason: "to-merge" }),
		]);
		expect(gitIn(repository, "rev-parse", "main")).toBe(main);
		expect(fake.prunes).toEqual([]);
	});
});

describe("the state stream", () => {
	test("sends the state at once, then a frame only when the state changes", async () => {
		const stream = await openStream<State>("/api/state/stream?project=orda");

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
		const stream = await openStream<State>("/api/state/stream?project=orda");

		await vi.waitFor(() => expect(stream.frames).toHaveLength(1));
		stream.close();
		await stream.ended;
		await sleep(100);

		const count = reads;

		await sleep(1_200);

		expect(reads).toBe(count);
	});

	test("ends with its reads when the server closes", async () => {
		const stream = await openStream<State>("/api/state/stream");

		await vi.waitFor(() => expect(stream.frames).toHaveLength(1));
		await server.close();
		await stream.ended;

		const count = reads;

		await sleep(1_200);

		expect(reads).toBe(count);
	});
});

describe("the runs", () => {
	const RUN_ID = "20261109T003123-8118c46d";
	const RUN_PATH = `/api/runs/${RUN_ID}`;

	/** A ship run that waits for an answer, with a line of each step and no agent on the head and footer lines. */
	const VIEW: RunView = {
		runId: RUN_ID,
		project: "orda",
		workflow: "ship",
		title: "Fix the tab bar",
		status: "waiting",
		runStatus: "waiting",
		ended: true,
		resumable: true,
		question: "Which tab goes first?",
		end: null,
		lines: [
			{ text: `run ${RUN_ID} ship waiting Fix the tab bar`, conversation: null },
			{ text: "✓ research", conversation: 12 },
			{ text: "… plan", conversation: 15 },
			{ text: "Which tab goes first?", conversation: null },
		],
	};

	/** The view reads of the run stream and the run routes. */
	let views = 0;

	beforeEach(() => {
		views = 0;

		fake.beforeView = async () => {
			views += 1;
		};
	});

	test("GET /api/runs/<id> gives the view of the run of the path", async () => {
		fake.views.set(RUN_ID, VIEW);
		fake.views.set("run-2", { ...VIEW, runId: "run-2", title: "Fix the list", lines: [] });

		expect(await call("GET", RUN_PATH)).toEqual({ status: 200, json: VIEW });
	});

	test.each([
		["GET", "/api/runs/..%2Fx", undefined],
		["GET", "/api/runs/..%2Fx/stream", undefined],
		["POST", "/api/runs/..%2Fx/stop", "{}"],
		["POST", "/api/runs/..%2Fx/resume", '{"answer":"a"}'],
	])("%s %s gets 400, reads no view and runs no command", async (method, path, body) => {
		expect(await call(method, path, body)).toEqual({
			status: 400,
			json: { error: '"..%2Fx": expected a run ID (letters, digits, _ and -)' },
		});
		expect(views).toBe(0);
		expect([...fake.stops, ...fake.resumes]).toEqual([]);
	});

	test.each([
		["GET", RUN_PATH, undefined],
		["GET", `${RUN_PATH}/stream`, undefined],
		["POST", `${RUN_PATH}/stop`, "{}"],
		["POST", `${RUN_PATH}/resume`, "{}"],
	])("%s %s of a gone run gets 404", async (method, path, body) => {
		fake.beforeCommand = async () => {
			throw new RunNotFound(`no run ${RUN_ID}`);
		};

		expect(await call(method, path, body)).toEqual({ status: 404, json: { error: `no run ${RUN_ID}` } });
	});

	test("stop and resume run their command on the run of the path, with the answer, and give its run ID", async () => {
		const reply = { status: 200, json: { runId: RUN_ID } };

		expect(await call("POST", `${RUN_PATH}/stop`, "{}")).toEqual(reply);
		expect(await call("POST", `${RUN_PATH}/resume`, "{}")).toEqual(reply);
		expect(await call("POST", `${RUN_PATH}/resume`, JSON.stringify({ answer: "-the inbox" }))).toEqual(reply);
		expect(fake.stops).toEqual([RUN_ID]);
		expect(fake.resumes).toStrictEqual([
			{ runId: RUN_ID, answer: undefined },
			{ runId: RUN_ID, answer: "-the inbox" },
		]);
	});

	test.each([
		["stop", "{}"],
		["resume", '{"answer":"a"}'],
	])("a %s whose command fails gets 409 with its error", async (command, body) => {
		fake.beforeCommand = async () => {
			throw new Conflict(`workflows: run ${RUN_ID} is not running`);
		};

		expect(await call("POST", `${RUN_PATH}/${command}`, body)).toEqual({
			status: 409,
			json: { error: `workflows: run ${RUN_ID} is not running` },
		});
	});

	test("the run stream sends the view at once, then a frame only when the view changes", async () => {
		fake.views.set(RUN_ID, VIEW);

		const stream = await openStream<RunView>(`${RUN_PATH}/stream`);

		try {
			expect(stream.response.status).toBe(200);
			expect(stream.response.headers.get("content-type")).toBe("text/event-stream; charset=utf-8");

			await vi.waitFor(() => expect(stream.frames).toHaveLength(1));

			expect(stream.frames[0]).toEqual(VIEW);

			await vi.waitFor(() => expect(views).toBeGreaterThanOrEqual(3), { timeout: 3_000 });

			expect(stream.frames).toHaveLength(1);

			const done: RunView = {
				...VIEW,
				status: "shipped",
				runStatus: "done",
				resumable: false,
				question: null,
				end: { report: ["shipped ship/tab-bar"] },
			};

			fake.views.set(RUN_ID, done);

			await vi.waitFor(() => expect(stream.frames).toHaveLength(2), { timeout: 3_000 });

			expect(stream.frames[1]).toEqual(done);
		} finally {
			stream.close();
		}
	});
});
