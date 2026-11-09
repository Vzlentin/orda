import { existsSync, mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import type { DatabaseSync, SQLInputValue, SQLOutputValue } from "node:sqlite";
import { describe, expect, test, vi } from "vite-plus/test";
import { NotFound, ProjectNotFound, type Store } from "../../src/store/database.ts";
import type { Task } from "../../src/store/schema.ts";
import { getSettings, setSettings } from "../../src/store/settings.ts";
import { createTask, decay, editTask, listTasks, moveTask, type NewTask, TaskNotFound } from "../../src/store/tasks.ts";
import {
	capture,
	changes,
	DAY,
	errorOf,
	FakeWorkflows,
	open,
	ordaFile,
	raw,
	rejectionOf,
	T0,
	taskOf,
	tempRoot,
	todo,
	UUID,
	useTempState,
	writeProjects,
} from "./helpers.ts";

useTempState();

/** The value of `PRAGMA <name>`, in its column `column`. */
function pragma(db: DatabaseSync, name: string, column = name): SQLOutputValue | undefined {
	const row = db.prepare(`PRAGMA ${name}`).get();

	return row?.[column];
}

function count(db: DatabaseSync, table: string): number {
	return Number(db.prepare(`SELECT count(*) AS n FROM ${table}`).get()?.n);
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
		expect(existsSync(join(tempRoot(), "state", "harness", "orda", "durable.sqlite"))).toBe(false);
	});

	test("opens main with no projects.json", () => {
		rmSync(join(tempRoot(), "config"), { recursive: true });

		expect(open("main").path).toBe(join(tempRoot(), "state", "harness", "main", "orda.sqlite"));
	});

	test("a second open keeps the tasks", () => {
		const first = open();
		const task = capture(first);

		first.db.close();

		expect(listTasks(open())).toEqual([task]);
	});

	test("a file with user_version = 2 does not open, and stays as it is", () => {
		mkdirSync(join(tempRoot(), "state", "harness", "orda"), { recursive: true });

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
		expect(existsSync(join(tempRoot(), "state"))).toBe(false);
	});

	test("a bad projects.json throws its own error, which is not NotFound", () => {
		writeProjects(JSON.stringify({ Bad: "/repo" }));

		const error = errorOf(() => open());

		expect(error).not.toBeInstanceOf(NotFound);
		expect(error.message).toBe(`${join(tempRoot(), "config", "harness", "projects.json")} has an invalid project: Bad`);
		expect(existsSync(join(tempRoot(), "state"))).toBe(false);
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

	test("the lifecycle: capture, park, back to the inbox, ready, done", async () => {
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

			expect(await moveTask(store, id, stage, new FakeWorkflows())).toEqual({
				...before,
				stage,
				...values,
				updatedAt: now,
			});
			expect(taskOf(store, id)).toMatchObject({ stage, ...values, createdAt: T0, updatedAt: now });
		}
	});

	test("a move into the inbox gives todo, also for a task that had another reason", async () => {
		const store = open();
		const port = new FakeWorkflows();
		const task = createTask(store, { title: "a", origin: "run", place: { stage: "inbox", reason: "failed" } });

		await moveTask(store, task.id, "ready", port);

		expect(await moveTask(store, task.id, "inbox", port)).toMatchObject({
			stage: "inbox",
			reason: "todo",
			parked: null,
		});
	});

	test("a move to the current stage writes nothing", async () => {
		const store = open();
		const port = new FakeWorkflows();
		const parley = createTask(store, { title: "a", origin: "parley", place: { stage: "inbox", reason: "parley" } });
		const parked = capture(store);

		vi.setSystemTime(T0 + 1_000);
		await moveTask(store, parked.id, "backlog", port);
		vi.setSystemTime(T0 + 2_000);

		const before = changes(store);

		expect(await moveTask(store, parley.id, "inbox", port)).toEqual(parley);
		expect(await moveTask(store, parked.id, "backlog", port)).toMatchObject({ parked: "move", updatedAt: T0 + 1_000 });
		expect(changes(store)).toBe(before);
	});

	test("a decayed task moved to the backlog keeps parked = 'decay'", async () => {
		const store = open();
		const { id } = capture(store);

		decay(store, T0 + 7 * DAY);
		vi.setSystemTime(T0 + 8 * DAY);

		expect(await moveTask(store, id, "backlog", new FakeWorkflows())).toMatchObject({
			parked: "decay",
			updatedAt: T0 + 7 * DAY,
		});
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

	test("moveTask refuses an unknown stage, and editTask a blank title or an unknown key, and the task stays", async () => {
		const store = open();
		const task = capture(store);

		vi.setSystemTime(T0 + 1_000);

		expect((await rejectionOf(moveTask(store, task.id, JSON.parse('"later"'), new FakeWorkflows()))).message).toMatch(
			/^moveTask: /,
		);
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

	test("a move or an edit of an unknown ID gives TaskNotFound", async () => {
		const store = open();

		capture(store);

		const errors = [
			await rejectionOf(moveTask(store, "nope", "done", new FakeWorkflows())),
			errorOf(() => editTask(store, "nope", { title: "a" })),
		];

		for (const error of errors) {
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
