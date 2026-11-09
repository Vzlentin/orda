import { rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, test, vi } from "vite-plus/test";
import { listParleys, parleyDir, writeParley } from "../../src/parley/files.ts";
import type { Store } from "../../src/store/database.ts";
import { parleyOwner, syncParleys } from "../../src/store/parleys.ts";
import { readState } from "../../src/store/state.ts";
import type { Task } from "../../src/store/schema.ts";
import { createTask, listTasks, moveTask } from "../../src/store/tasks.ts";
import {
	changes,
	FakeWorkflows,
	newParleyTask,
	open,
	parleyOf,
	T0,
	taskOf,
	tempRoot,
	useTempState,
	writeProjects,
} from "./helpers.ts";

useTempState();

/** The task of the parley `slug` in the project of `store`. */
function slugTask(store: Store, slug: string): Task {
	const task = listTasks(store).find((candidate) => candidate.parleySlug === slug);

	if (task === undefined) throw new Error(`no task for the parley ${slug}`);

	return task;
}

/** Syncs the list of the parley files into the project of `store`. */
async function sync(store: Store): Promise<void> {
	await syncParleys(store, listParleys().parleys, new FakeWorkflows());
}

describe("syncParleys", () => {
	test("an open parley that no project links gets one task in main, and a second sync writes nothing", async () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");
		const orda = open();

		await sync(orda);

		expect(listTasks(orda)).toEqual([]);

		await sync(main);

		const tasks = listTasks(main);

		expect(tasks).toEqual([newParleyTask("orda-mobile")]);

		vi.setSystemTime(T0 + 1_000);

		const before = changes(main);

		await sync(main);

		expect(listTasks(main)).toEqual(tasks);
		expect(changes(main)).toBe(before);
	});

	test("a slug that a task of another project links gets no task in main, and the state has it once", async () => {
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

		await sync(main);

		expect(listTasks(main)).toEqual([newParleyTask("other")]);
		expect((await readState(new FakeWorkflows())).tasks.filter((task) => task.parleySlug === "orda-mobile")).toEqual([
			{ ...linked, project: "orda", parley: parleyOf("orda-mobile"), run: null, merge: null },
		]);
	});

	test("a contract moves its inbox task to ready once; moved back into the inbox, it gets todo and stays", async () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		await sync(main);

		const task = slugTask(main, "orda-mobile");

		writeParley(parleyOf("orda-mobile", "contract"));
		vi.setSystemTime(T0 + 1_000);
		await sync(main);

		expect(taskOf(main, task.id)).toEqual({ ...task, stage: "ready", reason: null, updatedAt: T0 + 1_000 });

		vi.setSystemTime(T0 + 2_000);

		expect(await moveTask(main, task.id, "inbox", new FakeWorkflows())).toMatchObject({
			stage: "inbox",
			reason: "todo",
		});

		vi.setSystemTime(T0 + 3_000);

		const before = changes(main);

		await sync(main);

		expect(taskOf(main, task.id)).toMatchObject({ stage: "inbox", reason: "todo", updatedAt: T0 + 2_000 });
		expect(changes(main)).toBe(before);
	});

	test("a new contract parley that no project links is in ready after one sync", async () => {
		writeParley(parleyOf("orda-mobile", "contract"));

		const main = open("main");

		await sync(main);

		expect(listTasks(main)).toEqual([{ ...newParleyTask("orda-mobile"), stage: "ready", reason: null }]);
	});

	test("a parked task of an open parley stays in the backlog; moved into the inbox, it gets parley", async () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		await sync(main);

		const { id } = slugTask(main, "orda-mobile");

		vi.setSystemTime(T0 + 1_000);

		const parked = await moveTask(main, id, "backlog", new FakeWorkflows());

		vi.setSystemTime(T0 + 2_000);
		await sync(main);

		expect(taskOf(main, id)).toEqual({ ...parked, stage: "backlog", reason: null, parked: "move" });
		expect(await moveTask(main, id, "inbox", new FakeWorkflows())).toMatchObject({
			stage: "inbox",
			reason: "parley",
			updatedAt: T0 + 2_000,
		});

		const ready = await moveTask(main, id, "ready", new FakeWorkflows());

		await sync(main);

		expect(taskOf(main, id)).toEqual(ready);
	});

	test("a task whose file is gone does not change, and a move into the inbox gives todo until the file is back", async () => {
		writeParley(parleyOf("orda-mobile"));

		const main = open("main");

		await sync(main);

		const task = slugTask(main, "orda-mobile");

		rmSync(join(parleyDir(), "orda-mobile.json"));
		vi.setSystemTime(T0 + 1_000);

		const before = changes(main);

		await sync(main);

		expect(listTasks(main)).toEqual([task]);
		expect(changes(main)).toBe(before);
		expect((await readState(new FakeWorkflows(), "main")).tasks).toEqual([
			{ ...task, project: "main", parley: null, run: null, merge: null },
		]);

		await moveTask(main, task.id, "backlog", new FakeWorkflows());

		expect(await moveTask(main, task.id, "inbox", new FakeWorkflows())).toMatchObject({
			stage: "inbox",
			reason: "todo",
		});

		writeParley(parleyOf("orda-mobile"));
		vi.setSystemTime(T0 + 2_000);
		await sync(main);

		expect(taskOf(main, task.id)).toMatchObject({ stage: "inbox", reason: "parley", updatedAt: T0 + 2_000 });
	});

	test("a file that is not JSON gives one warning in the state of all projects, and a valid file next to it syncs", async () => {
		writeParley(parleyOf("orda-mobile"));

		const path = join(parleyDir(), "bad.json");

		writeFileSync(path, "{");

		const state = await readState(new FakeWorkflows());

		expect(state.warnings).toHaveLength(1);
		expect(state.warnings[0]?.startsWith(`${path}: not valid JSON: `)).toBe(true);
		expect(state.tasks).toEqual([
			{ ...newParleyTask("orda-mobile"), project: "main", parley: parleyOf("orda-mobile"), run: null, merge: null },
		]);
	});
});

describe("parleyOwner", () => {
	test("gives the first project of readProjects whose task links the slug, else main", async () => {
		writeProjects(JSON.stringify({ orda: join(tempRoot(), "orda"), web: join(tempRoot(), "web") }));

		for (const project of ["web", "orda", "main"]) {
			createTask(open(project), {
				title: "Orda on the phone",
				origin: "parley",
				place: { stage: "inbox", reason: "parley" },
				parleySlug: "orda-mobile",
			});
		}

		createTask(open("web"), {
			title: "The web layout",
			origin: "parley",
			place: { stage: "inbox", reason: "parley" },
			parleySlug: "web-layout",
		});

		expect(await parleyOwner("orda-mobile")).toBe("orda");
		expect(await parleyOwner("web-layout")).toBe("web");
		expect(await parleyOwner("other")).toBe("main");
	});
});
