import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync, type SQLInputValue, type SQLOutputValue } from "node:sqlite";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { Parley } from "../src/parley/check.ts";
import { listParleys, parleyDir, writeParley } from "../src/parley/files.ts";
import { NotFound, openStore, ProjectNotFound, type Store } from "../src/store/database.ts";
import { syncParleys } from "../src/store/parleys.ts";
import { getSettings, setSettings } from "../src/store/settings.ts";
import { readState } from "../src/store/state.ts";
import {
	createTask,
	decay,
	editTask,
	listTasks,
	moveTask,
	type NewTask,
	type Task,
	TaskNotFound,
} from "../src/store/tasks.ts";

const T0 = Date.UTC(2026, 10, 1);
const DAY = 86_400_000;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

let root: string;
let databases: DatabaseSync[] = [];

beforeEach(() => {
	root = mkdtempSync(join(tmpdir(), "orda-store-"));
	vi.stubEnv("HOME", root);
	vi.stubEnv("XDG_STATE_HOME", join(root, "state"));
	vi.stubEnv("XDG_CONFIG_HOME", join(root, "config"));
	writeProjects(JSON.stringify({ orda: join(root, "repo") }));
	vi.useFakeTimers({ toFake: ["Date"] });
	vi.setSystemTime(T0);
});

afterEach(() => {
	for (const db of databases) if (db.isOpen) db.close();

	databases = [];
	vi.useRealTimers();
	vi.unstubAllEnvs();
	rmSync(root, { recursive: true, force: true });
});

function writeProjects(text: string): void {
	mkdirSync(join(root, "config", "harness"), { recursive: true });
	writeFileSync(join(root, "config", "harness", "projects.json"), text);
}

/** The file of the project `orda`, from the contract: `statePaths("orda").dir/orda.sqlite`. */
function ordaFile(): string {
	return join(root, "state", "harness", "orda", "orda.sqlite");
}

function open(project = "orda"): Store {
	const store = openStore(project);

	databases.push(store.db);

	return store;
}

/** A second connection on `path`, with no Orda code in between. */
function raw(path = ordaFile()): DatabaseSync {
	const db = new DatabaseSync(path);

	databases.push(db);

	return db;
}

/** The value of `PRAGMA <name>`, in its column `column`. */
function pragma(db: DatabaseSync, name: string, column = name): SQLOutputValue | undefined {
	const row = db.prepare(`PRAGMA ${name}`).get();

	return row?.[column];
}

function count(db: DatabaseSync, table: string): number {
	return Number(db.prepare(`SELECT count(*) AS n FROM ${table}`).get()?.n);
}

/** The rows that the connection of `store` has changed since it opened, also with the same values. */
function changes(store: Store): number {
	return Number(store.db.prepare("SELECT total_changes() AS n").get()?.n);
}

function errorOf(run: () => void): Error {
	try {
		run();
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		expect(cause.message).not.toMatch(/\n/);

		return cause;
	}

	throw new Error("expected an error");
}

/** The input of a capture by the user: a todo task of the inbox. */
function todo(title = "Fix the tab bar"): NewTask {
	return { title, origin: "user", place: { stage: "inbox", reason: "todo" } };
}

function capture(store: Store, title?: string): Task {
	return createTask(store, todo(title));
}

/** Creates a task at the time `time`, and gives its ID. */
function createAt(store: Store, time: number, title: string, place: NewTask["place"]): string {
	vi.setSystemTime(time);

	return createTask(store, { title, origin: "user", place }).id;
}

/** Inserts a raw row: a valid todo task of the inbox, with `columns` in place of its columns. */
function insert(db: DatabaseSync, columns: Record<string, SQLInputValue>): void {
	db.prepare(
		`INSERT INTO tasks (id, title, stage, reason, parked, origin, created_at, updated_at)
		VALUES (:id, 'a task', :stage, :reason, :parked, :origin, 0, 0)`,
	).run({ id: crypto.randomUUID(), stage: "inbox", reason: "todo", parked: null, origin: "user", ...columns });
}

function taskOf(store: Store, id: string): Task {
	const task = listTasks(store).find((candidate) => candidate.id === id);

	if (task === undefined) throw new Error(`no task ${id}`);

	return task;
}

/** The task of the parley `slug` in the project of `store`. */
function slugTask(store: Store, slug: string): Task {
	const task = listTasks(store).find((candidate) => candidate.parleySlug === slug);

	if (task === undefined) throw new Error(`no task for the parley ${slug}`);

	return task;
}

/** A parley with one decision that has an own answer, and `design_sense`, so that it is valid as open and as contract. */
function parleyOf(slug: string, status: Parley["status"] = "open"): Parley {
	return {
		slug,
		status,
		title: `The ${slug} parley`,
		goal: "Decide the first tab.",
		design_sense: "one pane at a time",
		decisions: [
			{
				n: 1,
				title: "First tab",
				kind: "your call",
				options: [
					{ key: "a", label: "the inbox" },
					{ key: "b", label: "the agent" },
				],
				plan: "a",
				answer: "own",
				label: "the inbox and the agent",
				words: ["keep the `inbox` first"],
			},
		],
	};
}

/** The task that the sync of `main` creates at `time` for the open parley `slug`. */
function newParleyTask(slug: string, time = T0): Task {
	return {
		id: expect.stringMatching(UUID),
		title: `The ${slug} parley`,
		body: "",
		stage: "inbox",
		reason: "parley",
		parked: null,
		origin: "parley",
		parleySlug: slug,
		runId: null,
		runStatus: null,
		branch: null,
		head: null,
		createdAt: time,
		updatedAt: time,
	};
}

/** Syncs the list of the parley files into the project of `store`. */
function sync(store: Store): void {
	syncParleys(store, listParleys().parleys);
}

describe("openStore", () => {
	test("opens statePaths(project).dir/orda.sqlite, in WAL mode, with version 1 and a 5 s busy timeout", () => {
		const store = open();

		expect(store.path).toBe(ordaFile());
		expect(store.project).toBe("orda");
		expect(pragma(store.db, "busy_timeout", "timeout")).toBe(5_000);

		const db = raw();

		expect(pragma(db, "journal_mode")).toBe("wal");
		expect(pragma(db, "user_version")).toBe(1);
		expect(db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name").all()).toEqual([
			{ name: "settings" },
			{ name: "tasks" },
		]);
		expect(existsSync(join(root, "state", "harness", "orda", "durable.sqlite"))).toBe(false);
	});

	test("opens main with no projects.json", () => {
		rmSync(join(root, "config"), { recursive: true });

		expect(open("main").path).toBe(join(root, "state", "harness", "main", "orda.sqlite"));
	});

	test("a second open keeps the tasks", () => {
		const first = open();
		const task = capture(first);

		first.db.close();

		expect(listTasks(open())).toEqual([task]);
	});

	test("a file with user_version = 2 does not open, and stays as it is", () => {
		mkdirSync(join(root, "state", "harness", "orda"), { recursive: true });

		const db = raw();

		db.exec("PRAGMA user_version = 2");
		db.close();

		const error = errorOf(() => open());

		expect(error).not.toBeInstanceOf(NotFound);
		expect(error.message).toBe(`${ordaFile()}: schema version 2, expected 1 or a new file`);

		const after = raw();

		expect(pragma(after, "user_version")).toBe(2);
		expect(pragma(after, "journal_mode")).toBe("delete");
		expect(count(after, "sqlite_master")).toBe(0);
	});

	test.each(["nope", "../x", "Bad", ""])("the project name %j gives ProjectNotFound, and no folder appears", (name) => {
		const error = errorOf(() => open(name));

		expect(error).toBeInstanceOf(ProjectNotFound);
		expect(error).toBeInstanceOf(NotFound);
		expect(error).toMatchObject({ project: name, message: `${JSON.stringify(name)}: no such harness project` });
		expect(existsSync(join(root, "state"))).toBe(false);
	});

	test("a bad projects.json throws its own error, which is not NotFound", () => {
		writeProjects(JSON.stringify({ Bad: "/repo" }));

		const error = errorOf(() => open());

		expect(error).not.toBeInstanceOf(NotFound);
		expect(error.message).toBe(`${join(root, "config", "harness", "projects.json")} has an invalid project: Bad`);
		expect(existsSync(join(root, "state"))).toBe(false);
	});
});

describe("the CHECKs of the tasks table", () => {
	test("a valid row of each stage passes", () => {
		const db = raw(open().path);

		insert(db, {});
		insert(db, { stage: "backlog", reason: null, parked: "move" });
		insert(db, { stage: "backlog", reason: null, parked: "decay" });
		insert(db, { stage: "ready", reason: null });

		expect(count(db, "tasks")).toBe(4);
	});

	test.each<[string, Record<string, SQLInputValue>]>([
		["an inbox task with no reason", { reason: null }],
		["a backlog task with a reason", { stage: "backlog", reason: "todo", parked: "move" }],
		["a backlog task with no parked", { stage: "backlog", reason: null }],
		["an inbox task with parked", { parked: "move" }],
		["a ready task with a reason", { stage: "ready" }],
		["a ready task with parked", { stage: "ready", reason: null, parked: "decay" }],
		["an unknown stage", { stage: "later", reason: null }],
		["an unknown reason", { reason: "maybe" }],
		["an unknown origin", { origin: "bot" }],
		["an unknown parked", { stage: "backlog", reason: null, parked: "aside" }],
	])("a raw insert of %s fails", (_, columns) => {
		const db = raw(open().path);

		expect(() => insert(db, columns)).toThrow(/^CHECK constraint failed: /);
		expect(count(db, "tasks")).toBe(0);
	});
});

describe("tasks", () => {
	test("a capture is a todo task of the inbox with a random UUID", () => {
		const store = open();
		const task = capture(store);

		expect(task).toEqual({
			id: expect.stringMatching(UUID),
			title: "Fix the tab bar",
			body: "",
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
		expect(capture(store).id).not.toBe(task.id);
		expect(listTasks(store)).toHaveLength(2);
	});

	test("createTask keeps the body, the origin, the place, the parley slug and the run ID", () => {
		const store = open();

		expect(
			createTask(store, {
				title: "Orda on the phone",
				body: "the tab bar",
				origin: "parley",
				place: { stage: "inbox", reason: "parley" },
				parleySlug: "orda-mobile",
			}),
		).toMatchObject({
			body: "the tab bar",
			origin: "parley",
			stage: "inbox",
			reason: "parley",
			parleySlug: "orda-mobile",
		});
		expect(
			createTask(store, { title: "a run", origin: "run", place: { stage: "running" }, runId: "run-1" }),
		).toMatchObject({ stage: "running", reason: null, parked: null, runId: "run-1" });
		expect(
			createTask(store, { title: "later", origin: "agent", place: { stage: "backlog", parked: "move" } }),
		).toMatchObject({ stage: "backlog", reason: null, parked: "move" });
	});

	test("the lifecycle: capture, park, back to the inbox, ready, done", () => {
		const store = open();
		const { id } = capture(store);

		const steps: [Task["stage"], Partial<Task>][] = [
			["backlog", { reason: null, parked: "move" }],
			["inbox", { reason: "todo", parked: null }],
			["ready", { reason: null, parked: null }],
			["done", { reason: null, parked: null }],
		];

		for (const [index, [stage, values]] of steps.entries()) {
			const now = T0 + (index + 1) * 1_000;
			const before = taskOf(store, id);

			vi.setSystemTime(now);

			expect(moveTask(store, id, stage)).toEqual({ ...before, stage, ...values, updatedAt: now });
			expect(taskOf(store, id)).toMatchObject({ stage, ...values, createdAt: T0, updatedAt: now });
		}
	});

	test("a move into the inbox gives todo, also for a task that had another reason", () => {
		const store = open();
		const task = createTask(store, { title: "a", origin: "run", place: { stage: "inbox", reason: "failed" } });

		moveTask(store, task.id, "ready");

		expect(moveTask(store, task.id, "inbox")).toMatchObject({ stage: "inbox", reason: "todo", parked: null });
	});

	test("a move to the current stage writes nothing", () => {
		const store = open();
		const parley = createTask(store, { title: "a", origin: "parley", place: { stage: "inbox", reason: "parley" } });
		const parked = capture(store);

		vi.setSystemTime(T0 + 1_000);
		moveTask(store, parked.id, "backlog");
		vi.setSystemTime(T0 + 2_000);

		const before = changes(store);

		expect(moveTask(store, parley.id, "inbox")).toEqual(parley);
		expect(moveTask(store, parked.id, "backlog")).toMatchObject({ parked: "move", updatedAt: T0 + 1_000 });
		expect(changes(store)).toBe(before);
	});

	test("a decayed task moved to the backlog keeps parked = 'decay'", () => {
		const store = open();
		const { id } = capture(store);

		decay(store, T0 + 7 * DAY);
		vi.setSystemTime(T0 + 8 * DAY);

		expect(moveTask(store, id, "backlog")).toMatchObject({ parked: "decay", updatedAt: T0 + 7 * DAY });
	});

	test("an edit sets the title and the body, and keeps the other fields", () => {
		const store = open();
		const task = capture(store);

		vi.setSystemTime(T0 + 1_000);

		expect(editTask(store, task.id, { title: "Fix the tabs" })).toEqual({
			...task,
			title: "Fix the tabs",
			updatedAt: T0 + 1_000,
		});

		vi.setSystemTime(T0 + 2_000);

		expect(editTask(store, task.id, { body: "on the phone" })).toEqual({
			...task,
			title: "Fix the tabs",
			body: "on the phone",
			updatedAt: T0 + 2_000,
		});
	});

	test("an edit with the same values, or with no field, writes nothing", () => {
		const store = open();
		const task = createTask(store, { title: "a", body: "b", origin: "user", place: { stage: "ready" } });

		vi.setSystemTime(T0 + 1_000);

		const before = changes(store);

		expect(editTask(store, task.id, { title: "a", body: "b" })).toEqual(task);
		expect(editTask(store, task.id, {})).toEqual(task);
		expect(changes(store)).toBe(before);
	});

	test.each([
		["an empty title", '{"title": "", "origin": "user", "place": {"stage": "inbox", "reason": "todo"}}'],
		["a blank title", '{"title": " \\n\\t", "origin": "user", "place": {"stage": "inbox", "reason": "todo"}}'],
		["no title", '{"origin": "user", "place": {"stage": "inbox", "reason": "todo"}}'],
		["an inbox place with no reason", '{"title": "a", "origin": "user", "place": {"stage": "inbox"}}'],
		["a backlog place with no parked", '{"title": "a", "origin": "user", "place": {"stage": "backlog"}}'],
		["a ready place with a reason", '{"title": "a", "origin": "user", "place": {"stage": "ready", "reason": "todo"}}'],
		["an unknown stage", '{"title": "a", "origin": "user", "place": {"stage": "later"}}'],
		["an unknown reason", '{"title": "a", "origin": "user", "place": {"stage": "inbox", "reason": "maybe"}}'],
		["an unknown origin", '{"title": "a", "origin": "bot", "place": {"stage": "ready"}}'],
		["an empty parley slug", '{"title": "a", "origin": "user", "place": {"stage": "ready"}, "parleySlug": ""}'],
		["an unknown key", '{"title": "a", "origin": "user", "place": {"stage": "ready"}, "stage": "done"}'],
	])("createTask refuses %s, and writes no row", (_, text) => {
		const store = open();
		const input: NewTask = JSON.parse(text);

		expect(errorOf(() => createTask(store, input)).message).toMatch(/^createTask: /);
		expect(count(store.db, "tasks")).toBe(0);
	});

	test("moveTask refuses an unknown stage, and editTask a blank title or an unknown key, and the task stays", () => {
		const store = open();
		const task = capture(store);

		vi.setSystemTime(T0 + 1_000);

		expect(errorOf(() => moveTask(store, task.id, JSON.parse('"later"'))).message).toMatch(/^moveTask: /);
		expect(errorOf(() => editTask(store, task.id, { title: " " })).message).toMatch(/^editTask: title: /);
		expect(errorOf(() => editTask(store, task.id, JSON.parse('{"stage": "done"}'))).message).toBe(
			"editTask: stage: unknown key, expected one of title, body",
		);
		expect(listTasks(store)).toEqual([task]);
	});

	test("listTasks gives the stage order, the newest created first, and the newest row first on a tie", () => {
		const store = open();

		const ids = {
			oldInbox: createAt(store, T0, "old inbox", { stage: "inbox", reason: "todo" }),
			done: createAt(store, T0 + 1, "done", { stage: "done" }),
			firstTie: createAt(store, T0 + 2, "first tie", { stage: "inbox", reason: "parley" }),
			secondTie: createAt(store, T0 + 2, "second tie", { stage: "inbox", reason: "todo" }),
			running: createAt(store, T0 + 3, "running", { stage: "running" }),
			ready: createAt(store, T0 + 4, "ready", { stage: "ready" }),
			backlog: createAt(store, T0 + 5, "backlog", { stage: "backlog", parked: "move" }),
		};

		expect(listTasks(store).map((task) => task.id)).toEqual([
			ids.secondTie,
			ids.firstTie,
			ids.oldInbox,
			ids.backlog,
			ids.ready,
			ids.running,
			ids.done,
		]);
		expect(listTasks(store, { stage: "inbox" }).map((task) => task.id)).toEqual([
			ids.secondTie,
			ids.firstTie,
			ids.oldInbox,
		]);
		expect(listTasks(store, { stage: "done" }).map((task) => task.id)).toEqual([ids.done]);
		expect(errorOf(() => listTasks(store, JSON.parse('{"stage": "later"}'))).message).toMatch(/^listTasks: stage: /);
	});

	test("a move or an edit of an unknown ID gives TaskNotFound", () => {
		const store = open();

		capture(store);

		for (const run of [() => moveTask(store, "nope", "done"), () => editTask(store, "nope", { title: "a" })]) {
			const error = errorOf(run);

			expect(error).toBeInstanceOf(TaskNotFound);
			expect(error).toBeInstanceOf(NotFound);
			expect(error).toMatchObject({ project: "orda", id: "nope", message: 'orda: no task "nope"' });
		}
	});
});

describe("settings", () => {
	test("the defaults; setting them writes no row", () => {
		const store = open();
		const before = changes(store);

		expect(getSettings(store)).toEqual({ autoDrain: false, inboxDecayDays: 7 });
		expect(setSettings(store, { autoDrain: false, inboxDecayDays: 7 })).toEqual({
			autoDrain: false,
			inboxDecayDays: 7,
		});
		expect(count(store.db, "settings")).toBe(0);
		expect(changes(store)).toBe(before);
	});

	test("a change survives a reopen, and a partial change keeps the other key", () => {
		const first = open();

		expect(setSettings(first, { inboxDecayDays: 365 })).toEqual({ autoDrain: false, inboxDecayDays: 365 });
		expect(setSettings(first, { autoDrain: true, inboxDecayDays: 0 })).toEqual({ autoDrain: true, inboxDecayDays: 0 });
		expect(setSettings(first, { inboxDecayDays: 3 })).toEqual({ autoDrain: true, inboxDecayDays: 3 });

		first.db.close();

		const store = open();

		expect(getSettings(store)).toEqual({ autoDrain: true, inboxDecayDays: 3 });
		expect(store.db.prepare("SELECT key, value_json FROM settings ORDER BY key").all()).toEqual([
			{ key: "autoDrain", value_json: "true" },
			{ key: "inboxDecayDays", value_json: "3" },
		]);
	});

	test.each([
		['{"inboxDecayDays": 366}', "setSettings: inboxDecayDays: must be <= 365"],
		['{"inboxDecayDays": -1}', "setSettings: inboxDecayDays: must be >= 0"],
		['{"inboxDecayDays": 1.5}', "setSettings: inboxDecayDays: must be integer"],
		['{"autoDrain": "yes"}', "setSettings: autoDrain: must be boolean"],
		['{"theme": "dark"}', "setSettings: theme: unknown key, expected one of autoDrain, inboxDecayDays"],
	])("setSettings refuses %s, and the settings stay", (text, message) => {
		const store = open();

		setSettings(store, { inboxDecayDays: 3 });

		expect(errorOf(() => setSettings(store, JSON.parse(text))).message).toBe(message);
		expect(getSettings(store)).toEqual({ autoDrain: false, inboxDecayDays: 3 });
	});

	test.each([
		["inboxDecayDays", "366", "inboxDecayDays: must be <= 365"],
		["inboxDecayDays", "7,", "inboxDecayDays: not valid JSON: "],
		["autoDrain", '"yes"', "autoDrain: must be boolean"],
		["theme", '"dark"', "theme: unknown key, expected one of autoDrain, inboxDecayDays"],
	])("a stored %s of %s makes getSettings throw one line with the path and the key", (key, value, text) => {
		const store = open();

		raw().prepare("INSERT INTO settings (key, value_json) VALUES (?, ?)").run(key, value);

		expect(errorOf(() => getSettings(store)).message.startsWith(`${store.path}: settings: ${text}`)).toBe(true);
	});
});

describe("decay", () => {
	test("a todo task inboxDecayDays old moves to the backlog with parked = 'decay', and one 1 ms younger stays", () => {
		const store = open();
		const old = capture(store, "old");

		vi.setSystemTime(T0 + 1);

		const young = capture(store, "young");

		decay(store, T0 + 7 * DAY);

		expect(taskOf(store, old.id)).toEqual({
			...old,
			stage: "backlog",
			reason: null,
			parked: "decay",
			updatedAt: T0 + 7 * DAY,
		});
		expect(taskOf(store, young.id)).toEqual(young);
	});

	test("decay uses inboxDecayDays from the settings", () => {
		const store = open();
		const task = capture(store);

		setSettings(store, { inboxDecayDays: 2 });
		decay(store, T0 + 2 * DAY - 1);

		expect(taskOf(store, task.id)).toEqual(task);

		decay(store, T0 + 2 * DAY);

		expect(taskOf(store, task.id)).toMatchObject({ stage: "backlog", parked: "decay" });
	});

	test("decay counts from the last change, not from the creation", () => {
		const store = open();
		const { id } = capture(store);

		vi.setSystemTime(T0 + 5 * DAY);

		const task = editTask(store, id, { body: "still current" });

		decay(store, T0 + 7 * DAY);

		expect(taskOf(store, id)).toEqual(task);
	});

	test("with inboxDecayDays = 0, nothing moves", () => {
		const store = open();
		const task = capture(store);

		setSettings(store, { inboxDecayDays: 0 });
		decay(store, T0 + 400 * DAY);

		expect(listTasks(store)).toEqual([task]);
	});

	test.each<[string, NewTask]>([
		["a todo task with a parley slug", { ...todo(), parleySlug: "orda-mobile" }],
		["a todo task with a run ID", { ...todo(), runId: "run-1" }],
		["a waiting task of the inbox", { ...todo(), place: { stage: "inbox", reason: "waiting" } }],
		["a parley task of the inbox", { ...todo(), place: { stage: "inbox", reason: "parley" } }],
		["a ready task", { ...todo(), place: { stage: "ready" } }],
	])("%s stays", (_, input) => {
		const store = open();
		const task = createTask(store, input);

		decay(store, T0 + 30 * DAY);

		expect(listTasks(store)).toEqual([task]);
	});

	test("decay refuses a negative or fractional time", () => {
		const store = open();

		expect(errorOf(() => decay(store, 1.5)).message).toBe("decay: must be integer");
		expect(errorOf(() => decay(store, -1)).message).toBe("decay: must be >= 0");
	});
});

describe("syncParleys", () => {
	test("an open parley that no project links gets one task in main, and a second sync writes nothing", () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");
		const orda = open();

		sync(orda);

		expect(listTasks(orda)).toEqual([]);

		sync(main);

		const tasks = listTasks(main);

		expect(tasks).toEqual([newParleyTask("orda-mobile")]);

		vi.setSystemTime(T0 + 1_000);

		const before = changes(main);

		sync(main);

		expect(listTasks(main)).toEqual(tasks);
		expect(changes(main)).toBe(before);
	});

	test("a slug that a task of another project links gets no task in main, and the state has it once", () => {
		writeParley(parleyOf("orda-mobile"));
		writeParley(parleyOf("other"));

		const orda = open();

		const linked = createTask(orda, {
			title: "Orda on the phone",
			origin: "parley",
			place: { stage: "inbox", reason: "parley" },
			parleySlug: "orda-mobile",
		});

		const main = open("main");

		sync(main);

		expect(listTasks(main)).toEqual([newParleyTask("other")]);
		expect(readState().tasks.filter((task) => task.parleySlug === "orda-mobile")).toEqual([
			{ ...linked, project: "orda", parley: parleyOf("orda-mobile") },
		]);
	});

	test("a contract moves its inbox task to ready once; moved back into the inbox, it gets todo and stays", () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		sync(main);

		const task = slugTask(main, "orda-mobile");

		writeParley(parleyOf("orda-mobile", "contract"));
		vi.setSystemTime(T0 + 1_000);
		sync(main);

		expect(taskOf(main, task.id)).toEqual({ ...task, stage: "ready", reason: null, updatedAt: T0 + 1_000 });

		vi.setSystemTime(T0 + 2_000);

		expect(moveTask(main, task.id, "inbox")).toMatchObject({ stage: "inbox", reason: "todo" });

		vi.setSystemTime(T0 + 3_000);

		const before = changes(main);

		sync(main);

		expect(taskOf(main, task.id)).toMatchObject({ stage: "inbox", reason: "todo", updatedAt: T0 + 2_000 });
		expect(changes(main)).toBe(before);
	});

	test("a new contract parley that no project links is in ready after one sync", () => {
		writeParley(parleyOf("orda-mobile", "contract"));

		const main = open("main");

		sync(main);

		expect(listTasks(main)).toEqual([{ ...newParleyTask("orda-mobile"), stage: "ready", reason: null }]);
	});

	test("a parked task of an open parley stays in the backlog; moved into the inbox, it gets parley", () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		sync(main);

		const { id } = slugTask(main, "orda-mobile");

		vi.setSystemTime(T0 + 1_000);

		const parked = moveTask(main, id, "backlog");

		vi.setSystemTime(T0 + 2_000);
		sync(main);

		expect(taskOf(main, id)).toEqual({ ...parked, stage: "backlog", reason: null, parked: "move" });
		expect(moveTask(main, id, "inbox")).toMatchObject({ stage: "inbox", reason: "parley", updatedAt: T0 + 2_000 });

		const ready = moveTask(main, id, "ready");

		sync(main);

		expect(taskOf(main, id)).toEqual(ready);
	});

	test("a task whose file is gone does not change, and a move into the inbox gives todo until the file is back", () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		sync(main);

		const task = slugTask(main, "orda-mobile");

		rmSync(join(parleyDir(), "orda-mobile.json"));
		vi.setSystemTime(T0 + 1_000);

		const before = changes(main);

		sync(main);

		expect(listTasks(main)).toEqual([task]);
		expect(changes(main)).toBe(before);
		expect(readState("main").tasks).toEqual([{ ...task, project: "main", parley: null }]);

		moveTask(main, task.id, "backlog");

		expect(moveTask(main, task.id, "inbox")).toMatchObject({ stage: "inbox", reason: "todo" });

		writeParley(parleyOf("orda-mobile"));
		vi.setSystemTime(T0 + 2_000);
		sync(main);

		expect(taskOf(main, task.id)).toMatchObject({ stage: "inbox", reason: "parley", updatedAt: T0 + 2_000 });
	});

	test("a file that is not JSON gives one warning in the state of all projects, and a valid file next to it syncs", () => {
		writeParley(parleyOf("orda-mobile"));

		const path = join(parleyDir(), "bad.json");

		writeFileSync(path, "{");

		const state = readState();

		expect(state.warnings).toHaveLength(1);
		expect(state.warnings[0]?.startsWith(`${path}: not valid JSON: `)).toBe(true);
		expect(state.tasks).toEqual([
			{ ...newParleyTask("orda-mobile"), project: "main", parley: parleyOf("orda-mobile") },
		]);
	});
});

describe("readState", () => {
	test("the state of one project has only its project, its tasks and its settings", () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const task = capture(orda);

		capture(open("main"));
		writeParley(parleyOf("orda-mobile"));

		expect(readState("orda")).toEqual({
			projects: ["orda"],
			tasks: [{ ...task, project: "orda", parley: null }],
			settings: { orda: { autoDrain: false, inboxDecayDays: 2 } },
			warnings: [],
		});
	});

	test("the state of all projects: main then the projects, each task with its project and parley", () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const inOrda = capture(orda, "in orda");
		const inMain = capture(open("main"), "in main");

		writeParley(parleyOf("orda-mobile"));
		vi.setSystemTime(T0 + 1_000);

		expect(readState()).toEqual({
			projects: ["main", "orda"],
			tasks: [
				{ ...newParleyTask("orda-mobile", T0 + 1_000), project: "main", parley: parleyOf("orda-mobile") },
				{ ...inMain, project: "main", parley: null },
				{ ...inOrda, project: "orda", parley: null },
			],
			settings: { main: { autoDrain: false, inboxDecayDays: 7 }, orda: { autoDrain: false, inboxDecayDays: 2 } },
			warnings: [],
		});
	});

	test("the state read runs decay at the time of the read", () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const task = capture(orda);

		vi.setSystemTime(T0 + 2 * DAY);

		expect(readState().tasks).toEqual([
			{
				...task,
				stage: "backlog",
				reason: null,
				parked: "decay",
				updatedAt: T0 + 2 * DAY,
				project: "orda",
				parley: null,
			},
		]);
	});

	test("the state of an unknown project gives ProjectNotFound", () => {
		expect(errorOf(() => readState("nope"))).toBeInstanceOf(ProjectNotFound);
	});
});
