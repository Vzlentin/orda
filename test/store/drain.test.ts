import { describe, expect, test, vi } from "vite-plus/test";
import { listParleys, writeParley } from "../../src/parley/files.ts";
import { Conflict, type Store } from "../../src/store/database.ts";
import { drain, drainAll } from "../../src/store/drain.ts";
import { syncParleys } from "../../src/store/parleys.ts";
import { syncRuns } from "../../src/store/runs.ts";
import { setSettings } from "../../src/store/settings.ts";
import { readState } from "../../src/store/state.ts";
import type { Task } from "../../src/store/schema.ts";
import { createTask, listTasks, moveTask, placeRunTask, TaskNotFound } from "../../src/store/tasks.ts";
import {
	capture,
	FakeWorkflows,
	listed,
	newParleyTask,
	open,
	parleyOf,
	rejectionOf,
	T0,
	taskOf,
	todo,
	useTempState,
} from "./helpers.ts";

useTempState();

/** Creates a task in `ready` at the time `time`. */
function readyAt(store: Store, time: number, title: string, body = ""): Task {
	vi.setSystemTime(time);

	return createTask(store, { ...todo(title), body, place: { stage: "ready" } });
}

/** `task` after a start at `time` of its run `runId`. */
function startedTask(task: Task, runId: string, time: number): Task {
	return {
		...task,
		stage: "running",
		reason: null,
		parked: null,
		runId,
		runStatus: null,
		branch: null,
		head: null,
		updatedAt: time,
	};
}

describe("drain", () => {
	test("the drain starts the ready tasks in list order, with the title and the body as the work item", async () => {
		const store = open();
		const first = readyAt(store, T0, "Fix the tab bar");
		const second = readyAt(store, T0 + 1, "Fix the tabs", "on the phone\n");
		const blank = readyAt(store, T0 + 2, "Fix the pane", " \n\t");
		const other = capture(store, "not ready");
		const fake = new FakeWorkflows();

		vi.setSystemTime(T0 + 1_000);

		expect(await drain("orda", fake)).toEqual([
			{ project: "orda", taskId: blank.id, runId: "started-1" },
			{ project: "orda", taskId: second.id, runId: "started-2" },
			{ project: "orda", taskId: first.id, runId: "started-3" },
		]);
		expect(fake.starts).toEqual([
			{ project: "orda", item: "Fix the pane" },
			{ project: "orda", item: "Fix the tabs\n\non the phone\n" },
			{ project: "orda", item: "Fix the tab bar" },
		]);
		expect(listTasks(store)).toEqual([
			other,
			startedTask(blank, "started-1", T0 + 1_000),
			startedTask(second, "started-2", T0 + 1_000),
			startedTask(first, "started-3", T0 + 1_000),
		]);
	});

	test("a drained task loses the run columns of its old run, and the next sync places it once", async () => {
		const store = open();
		const { id } = createTask(store, { ...todo(), place: { stage: "ready" }, runId: "run-1" });
		const columns = { runStatus: "done", branch: "ship/tab-bar", head: "abc123" };
		const ready = placeRunTask(store, id, { stage: "ready" }, columns);
		const fake = new FakeWorkflows();

		vi.setSystemTime(T0 + 1_000);
		await drain("orda", fake);

		expect(listTasks(store)).toEqual([startedTask(ready, "started-1", T0 + 1_000)]);

		fake.runs.set("orda", [listed("started-1", "running")]);
		vi.setSystemTime(T0 + 2_000);

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([
			{ ...startedTask(ready, "started-1", T0 + 1_000), runStatus: "running", updatedAt: T0 + 2_000 },
		]);
	});

	test("a run that a sync lists before the drain writes its task gets no task of its own", async () => {
		const store = open();
		const task = readyAt(store, T0, "Fix the tab bar");
		const fake = new FakeWorkflows();

		fake.beforeStart = async () => {
			fake.runs.set("orda", [listed("started-1", "running")]);
			await syncRuns(open(), fake);
		};

		vi.setSystemTime(T0 + 1_000);
		await drain("orda", fake);

		expect(listTasks(store)).toEqual([startedTask(task, "started-1", T0 + 1_000)]);

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([{ ...startedTask(task, "started-1", T0 + 1_000), runStatus: "running" }]);
	});

	test("the given task IDs start in their order, each once", async () => {
		const store = open();
		const first = readyAt(store, T0, "first");
		const second = readyAt(store, T0 + 1, "second");
		const fake = new FakeWorkflows();

		expect(await drain("orda", fake, [first.id, second.id, first.id])).toEqual([
			{ project: "orda", taskId: first.id, runId: "started-1" },
			{ project: "orda", taskId: second.id, runId: "started-2" },
		]);
		expect(fake.starts.map((start) => start.item)).toEqual(["first", "second"]);
	});

	test("an unknown ID gives TaskNotFound, a task that is not ready gives Conflict, and nothing starts", async () => {
		const store = open();
		const ready = readyAt(store, T0, "ready");
		const other = capture(store, "not ready");
		const before = listTasks(store);
		const fake = new FakeWorkflows();

		const unknown = await rejectionOf(drain("orda", fake, [ready.id, "nope"]));

		expect(unknown).toBeInstanceOf(TaskNotFound);
		expect(unknown.message).toBe('orda: no task "nope"');

		const conflict = await rejectionOf(drain("orda", fake, [ready.id, other.id]));

		expect(conflict).toBeInstanceOf(Conflict);
		expect(conflict.message).toBe(`drain: orda: task ${JSON.stringify(other.id)} is in inbox, not in ready`);
		expect((await rejectionOf(drain("orda", fake, JSON.parse("[1]")))).message).toBe(
			"drain: taskIds[0]: must be string",
		);
		expect(fake.starts).toEqual([]);
		expect(listTasks(store)).toEqual(before);
	});

	test("a failed start leaves the task that started before it in running, and the next one in ready", async () => {
		const store = open();
		const first = readyAt(store, T0, "first");
		const second = readyAt(store, T0 + 1, "second");
		const fake = new FakeWorkflows();

		fake.beforeStart = async () => {
			if (fake.starts.length === 2) throw new Error("workflows ship: no host");
		};

		vi.setSystemTime(T0 + 1_000);

		expect((await rejectionOf(drain("orda", fake))).message).toBe("workflows ship: no host");
		expect(listTasks(store)).toEqual([first, startedTask(second, "started-1", T0 + 1_000)]);
	});

	test("the drain reads each task again before its start, and skips a task that left ready", async () => {
		const store = open();
		const first = readyAt(store, T0, "first");
		const second = readyAt(store, T0 + 1, "second");
		const fake = new FakeWorkflows();

		fake.beforeStart = async () => {
			await moveTask(open(), first.id, "backlog", fake);
		};

		expect(await drain("orda", fake)).toEqual([{ project: "orda", taskId: second.id, runId: "started-1" }]);
		expect(taskOf(store, first.id)).toMatchObject({ stage: "backlog", runId: null });
	});

	test("drainAll drains main first, then each project", async () => {
		const orda = readyAt(open(), T0, "in orda");
		const main = readyAt(open("main"), T0 + 1, "in main");
		const fake = new FakeWorkflows();

		expect(await drainAll(fake)).toEqual([
			{ project: "main", taskId: main.id, runId: "started-1" },
			{ project: "orda", taskId: orda.id, runId: "started-2" },
		]);
		expect(fake.starts).toEqual([
			{ project: "main", item: "in main" },
			{ project: "orda", item: "in orda" },
		]);
	});
});

describe("autoDrain", () => {
	test("with autoDrain on, a move into ready starts the run of the task, and a move from ready to ready starts nothing", async () => {
		const store = open();

		setSettings(store, { autoDrain: true });

		const task = capture(store);
		const ready = readyAt(store, T0 + 1, "already ready");
		const fake = new FakeWorkflows();

		vi.setSystemTime(T0 + 1_000);

		expect(await moveTask(store, task.id, "ready", fake)).toEqual(startedTask(task, "started-1", T0 + 1_000));
		expect(await moveTask(store, ready.id, "ready", fake)).toEqual(ready);
		expect(fake.starts).toEqual([{ project: "orda", item: "Fix the tab bar" }]);
	});

	test("with autoDrain on, a new contract parley in main starts one run, and a second state read starts no other", async () => {
		writeParley(parleyOf("orda-mobile", "contract"));
		setSettings(open("main"), { autoDrain: true });

		const fake = new FakeWorkflows();
		const state = await readState(fake, "main");

		expect(state.tasks).toEqual([
			{
				...newParleyTask("orda-mobile"),
				stage: "running",
				reason: null,
				runId: "started-1",
				project: "main",
				parley: parleyOf("orda-mobile", "contract"),
				run: null,
				merge: null,
			},
		]);
		expect(fake.starts).toEqual([{ project: "main", item: "The orda-mobile parley" }]);

		await readState(fake, "main");

		expect(fake.starts).toHaveLength(1);
	});

	test("with autoDrain off, a move into ready and a contract parley start nothing", async () => {
		writeParley(parleyOf("orda-mobile", "contract"));

		const main = open("main");
		const task = capture(main);
		const fake = new FakeWorkflows();

		vi.setSystemTime(T0 + 1_000);

		expect(await moveTask(main, task.id, "ready", fake)).toMatchObject({ stage: "ready", runId: null });

		await syncParleys(main, listParleys().parleys, fake);

		expect(listTasks(main).map((candidate) => [candidate.stage, candidate.runId])).toEqual([
			["ready", null],
			["ready", null],
		]);
		expect(fake.starts).toEqual([]);
	});
});
