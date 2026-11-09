import { existsSync } from "node:fs";
import { join } from "node:path";
import type { ListedRun } from "@vzlentin/workflows/runs";
import { describe, expect, test, vi } from "vite-plus/test";
import type { Store } from "../../src/store/database.ts";
import { syncRuns } from "../../src/store/runs.ts";
import type { PlaceColumns, Task } from "../../src/store/schema.ts";
import { createTask, listTasks, moveTask } from "../../src/store/tasks.ts";
import { type RunResult, workflowsPort } from "../../src/store/workflows.ts";
import {
	changes,
	listed,
	newRunTask,
	open,
	ordaRuns,
	RUNNING,
	SHIPPED,
	T0,
	TO_MERGE,
	taskOf,
	tempRoot,
	todo,
	useTempState,
} from "./helpers.ts";

useTempState();

const DONE: PlaceColumns = { stage: "done", reason: null, parked: null };

/** The task of the run `runId` in the project of `store`. */
function runTask(store: Store, runId: string): Task {
	const task = listTasks(store).find((candidate) => candidate.runId === runId);

	if (task === undefined) throw new Error(`no task for the run ${runId}`);

	return task;
}

describe("syncRuns", () => {
	test.each<[string, ListedRun["run"], RunResult, PlaceColumns, string | null, string | null]>([
		["running", "running", SHIPPED, RUNNING, null, null],
		["earlier-version", "earlier-version", SHIPPED, RUNNING, null, null],
		["later-version", "later-version", SHIPPED, RUNNING, null, null],
		["waiting", "waiting", SHIPPED, { stage: "inbox", reason: "waiting", parked: null }, null, null],
		["failed", "failed", SHIPPED, { stage: "inbox", reason: "failed", parked: null }, null, null],
		["aborted", "aborted", SHIPPED, { stage: "inbox", reason: "failed", parked: null }, null, null],
		["orphaned", "orphaned", SHIPPED, { stage: "inbox", reason: "failed", parked: null }, null, null],
		["done with a branch and a head", "done", SHIPPED, TO_MERGE, "ship/tab-bar", "abc123"],
		["done with a branch and no head", "done", { branch: "ship/tab-bar" }, TO_MERGE, "ship/tab-bar", null],
		[
			"done with a head that is not a string",
			"done",
			{ branch: "ship/tab-bar", head: 7 },
			TO_MERGE,
			"ship/tab-bar",
			null,
		],
		["done with no branch", "done", { status: "merged", head: "abc123" }, DONE, null, null],
		["done with a branch that is not a string", "done", { branch: null, head: "abc123" }, DONE, null, null],
		["done with no result", "done", undefined, DONE, null, null],
	])("a new %s run gets a task in its place", async (_, run, result, place, branch, head) => {
		const store = open();
		const fake = ordaRuns(listed("run-1", run));

		fake.results.set("run-1", result);

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([newRunTask("run-1", place, { runStatus: run, branch, head })]);
		expect(fake.reads).toEqual(run === "done" ? ["run-1"] : []);
	});

	test("an unstarted run gets no task, and the sync writes nothing", async () => {
		const store = open();
		const before = changes(store);
		const fake = ordaRuns(listed("run-1", "unstarted"));

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([]);
		expect(changes(store)).toBe(before);
		expect(fake.reads).toEqual([]);
	});

	test("the first sync reads only the results of the done runs; a second sync writes nothing and reads no result", async () => {
		const store = open();

		const fake = ordaRuns(
			listed("run-5", "done"),
			listed("run-4", "failed"),
			listed("run-3", "done"),
			listed("run-2", "waiting"),
			listed("run-1", "running"),
		);

		fake.results.set("run-5", SHIPPED);
		fake.results.set("run-4", SHIPPED);
		fake.results.set("run-3", { status: "merged" });

		await syncRuns(store, fake);

		const tasks = listTasks(store);

		expect(tasks.map((task) => [task.runId, task.stage, task.reason])).toEqual([
			["run-5", "inbox", "to-merge"],
			["run-4", "inbox", "failed"],
			["run-2", "inbox", "waiting"],
			["run-1", "running", null],
			["run-3", "done", null],
		]);
		expect(fake.reads).toEqual(["run-3", "run-5"]);

		vi.setSystemTime(T0 + 1_000);

		const before = changes(store);

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual(tasks);
		expect(changes(store)).toBe(before);
		expect(fake.reads).toEqual(["run-3", "run-5"]);
	});

	test("a change from running to waiting, to failed and to done with a branch moves the task, with the branch and head of the result", async () => {
		const store = open();
		const fake = ordaRuns(listed("run-1", "running"));

		fake.results.set("run-1", SHIPPED);

		await syncRuns(store, fake);

		const task = runTask(store, "run-1");

		expect(task).toEqual(newRunTask("run-1", RUNNING, { runStatus: "running", branch: null, head: null }));

		vi.setSystemTime(T0 + 1_000);
		fake.runs.set("orda", [listed("run-1", "waiting")]);
		await syncRuns(store, fake);

		expect(taskOf(store, task.id)).toEqual({
			...task,
			stage: "inbox",
			reason: "waiting",
			runStatus: "waiting",
			updatedAt: T0 + 1_000,
		});

		vi.setSystemTime(T0 + 2_000);
		fake.runs.set("orda", [listed("run-1", "failed")]);
		await syncRuns(store, fake);

		expect(taskOf(store, task.id)).toEqual({
			...task,
			stage: "inbox",
			reason: "failed",
			runStatus: "failed",
			updatedAt: T0 + 2_000,
		});
		expect(fake.reads).toEqual([]);

		vi.setSystemTime(T0 + 3_000);
		fake.runs.set("orda", [listed("run-1", "done")]);
		await syncRuns(store, fake);

		expect(taskOf(store, task.id)).toEqual({
			...task,
			stage: "inbox",
			reason: "to-merge",
			runStatus: "done",
			branch: "ship/tab-bar",
			head: "abc123",
			updatedAt: T0 + 3_000,
		});
		expect(fake.reads).toEqual(["run-1"]);
	});

	test("a change from running to done with no branch moves the task to done", async () => {
		const store = open();
		const fake = ordaRuns(listed("run-1", "running"));

		await syncRuns(store, fake);

		const task = runTask(store, "run-1");

		vi.setSystemTime(T0 + 1_000);
		fake.runs.set("orda", [listed("run-1", "done")]);
		fake.results.set("run-1", { status: "merged", head: "abc123" });
		await syncRuns(store, fake);

		expect(taskOf(store, task.id)).toEqual({ ...task, stage: "done", runStatus: "done", updatedAt: T0 + 1_000 });
	});

	test("a to-merge task that the user moves to done stays there, until its run status changes", async () => {
		const store = open();
		const fake = ordaRuns(listed("run-1", "done"));

		fake.results.set("run-1", SHIPPED);

		await syncRuns(store, fake);

		const { id } = runTask(store, "run-1");

		vi.setSystemTime(T0 + 1_000);

		const moved = await moveTask(store, id, "done", fake);

		vi.setSystemTime(T0 + 2_000);

		const before = changes(store);

		await syncRuns(store, fake);

		expect(taskOf(store, id)).toEqual(moved);
		expect(changes(store)).toBe(before);
		expect(fake.reads).toEqual(["run-1"]);

		fake.runs.set("orda", [listed("run-1", "running")]);
		await syncRuns(store, fake);

		expect(taskOf(store, id)).toEqual({
			...moved,
			stage: "running",
			runStatus: "running",
			branch: null,
			head: null,
			updatedAt: T0 + 2_000,
		});
	});

	test("a run whose task has its run ID gets no second task; the task keeps its ID, origin and title", async () => {
		const store = open();
		const started = createTask(store, { ...todo(), place: { stage: "running" }, runId: "run-1" });
		const fake = ordaRuns(listed("run-1", "waiting"));

		vi.setSystemTime(T0 + 1_000);
		await syncRuns(store, fake);
		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([
			{
				...started,
				stage: "inbox",
				reason: "waiting",
				runStatus: "waiting",
				updatedAt: T0 + 1_000,
			},
		]);
	});

	test("new runs are created oldest first, so the newest run lists first", async () => {
		const store = open();

		await syncRuns(store, ordaRuns(listed("run-2", "running"), listed("run-1", "running")));

		expect(listTasks(store).map((task) => task.runId)).toEqual(["run-2", "run-1"]);
	});

	test("with the real port, a project with no host store has no runs, and the sync writes nothing", async () => {
		const store = open();
		const before = changes(store);

		expect(await syncRuns(store, workflowsPort)).toEqual([]);
		expect(listTasks(store)).toEqual([]);
		expect(changes(store)).toBe(before);
		expect(existsSync(join(tempRoot(), "state", "harness", "orda", "durable.sqlite"))).toBe(false);
	});

	test("a done run whose task another sync changes during the result reads stays for the next sync", async () => {
		const store = open();
		const fake = ordaRuns(listed("run-1", "done"));

		fake.results.set("run-1", SHIPPED);

		await syncRuns(store, fake);

		const other = ordaRuns(listed("run-1", "running"));

		fake.runs.set("orda", [listed("run-2", "done"), listed("run-1", "done")]);
		fake.results.set("run-2", { status: "merged" });

		fake.beforeResult = async () => {
			await syncRuns(open(), other);
		};

		await syncRuns(store, fake);

		expect(runTask(store, "run-1")).toMatchObject({ stage: "running", runStatus: "running", branch: null });
		expect(runTask(store, "run-2")).toMatchObject({ stage: "done", runStatus: "done" });

		fake.beforeResult = async () => {};

		await syncRuns(store, fake);

		expect(runTask(store, "run-1")).toMatchObject({
			stage: "inbox",
			reason: "to-merge",
			runStatus: "done",
			branch: "ship/tab-bar",
			head: "abc123",
		});
		expect(fake.reads).toEqual(["run-1", "run-2", "run-1"]);
	});

	test.each<[ListedRun["run"], string, "beforeRuns" | "beforeResult"]>([
		["running", "its list", "beforeRuns"],
		["waiting", "its list", "beforeRuns"],
		["running", "its result reads", "beforeResult"],
		["waiting", "its result reads", "beforeResult"],
	])(
		"a sync whose list gives %s for a running task leaves it, when a newer sync and the user move it during %s",
		async (status, _, hook) => {
			const store = open();
			const fake = ordaRuns(listed("run-1", "running"));

			await syncRuns(store, fake);

			const task = runTask(store, "run-1");
			const newer = ordaRuns(listed("run-1", "done"));

			newer.results.set("run-1", SHIPPED);
			fake.runs.set("orda", [listed("run-2", "done"), listed("run-1", status)]);
			fake.results.set("run-2", { status: "merged" });

			fake[hook] = async () => {
				const other = open();

				await syncRuns(other, newer);
				vi.setSystemTime(T0 + 1_000);
				await moveTask(other, task.id, "done", newer);
			};

			await syncRuns(store, fake);

			const moved = {
				...task,
				stage: "done",
				runStatus: "done",
				branch: "ship/tab-bar",
				head: "abc123",
				updatedAt: T0 + 1_000,
			};

			expect(taskOf(store, task.id)).toEqual(moved);
			expect(runTask(store, "run-2")).toMatchObject({ stage: "done", runStatus: "done" });

			const before = changes(store);

			await syncRuns(store, newer);

			expect(taskOf(store, task.id)).toEqual(moved);
			expect(changes(store)).toBe(before);
		},
	);

	test.each<[string, "beforeRuns" | "beforeResult"]>([
		["its list", "beforeRuns"],
		["its result reads", "beforeResult"],
	])("a run task that a newer sync creates and the user moves during %s stays where he put it", async (_, hook) => {
		const store = open();
		const fake = ordaRuns(listed("run-2", "done"), listed("run-1", "running"));
		const newer = ordaRuns(listed("run-1", "done"));

		newer.results.set("run-1", SHIPPED);
		fake.results.set("run-2", { status: "merged" });

		fake[hook] = async () => {
			const other = open();

			await syncRuns(other, newer);
			vi.setSystemTime(T0 + 1_000);
			await moveTask(other, runTask(other, "run-1").id, "done", newer);
		};

		await syncRuns(store, fake);

		expect(listTasks(store)).toEqual([
			newRunTask("run-2", DONE, { runStatus: "done", branch: null, head: null }, T0 + 1_000),
			{
				...newRunTask("run-1", DONE, { runStatus: "done", branch: "ship/tab-bar", head: "abc123" }),
				updatedAt: T0 + 1_000,
			},
		]);
	});
});
