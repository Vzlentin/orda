import { describe, expect, test, vi } from "vite-plus/test";
import { writeParley } from "../../src/parley/files.ts";
import { ProjectNotFound } from "../../src/store/database.ts";
import { setSettings } from "../../src/store/settings.ts";
import { readState } from "../../src/store/state.ts";
import { createTask } from "../../src/store/tasks.ts";
import {
	capture,
	DAY,
	FakeWorkflows,
	listed,
	newParleyTask,
	newRunTask,
	open,
	ordaRuns,
	parleyOf,
	RUNNING,
	SHIPPED,
	T0,
	TO_MERGE,
	todo,
	useTempState,
} from "./helpers.ts";

useTempState();

describe("readState", () => {
	test("each run task has the summary of its run; a task with no run or an unlisted run has null", async () => {
		const orda = open();
		const own = capture(orda, "no run");
		const unlisted = createTask(orda, { ...todo("an unlisted run"), runId: "run-0" });
		const fake = ordaRuns({ ...listed("run-2", "done"), status: "shipped" }, listed("run-1", "running"));

		fake.results.set("run-2", SHIPPED);
		vi.setSystemTime(T0 + 1_000);

		expect((await readState(fake)).tasks).toEqual([
			{
				...newRunTask("run-2", TO_MERGE, { runStatus: "done", branch: "ship/tab-bar", head: "abc123" }, T0 + 1_000),
				project: "orda",
				parley: null,
				run: { runId: "run-2", workflow: "ship", title: "Run run-2", status: "shipped", runStatus: "done" },
				merge: { base: "main", diffStat: null },
			},
			{ ...unlisted, project: "orda", parley: null, run: null, merge: null },
			{ ...own, project: "orda", parley: null, run: null, merge: null },
			{
				...newRunTask("run-1", RUNNING, { runStatus: "running", branch: null, head: null }, T0 + 1_000),
				project: "orda",
				parley: null,
				run: { runId: "run-1", workflow: "ship", title: "Run run-1", status: "running", runStatus: "running" },
				merge: null,
			},
		]);
	});

	test("the state of one project has only its project, its tasks and its settings", async () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const task = capture(orda);

		capture(open("main"));
		writeParley(parleyOf("orda-mobile"));

		expect(await readState(new FakeWorkflows(), "orda")).toEqual({
			projects: ["orda"],
			tasks: [{ ...task, project: "orda", parley: null, run: null, merge: null }],
			settings: { orda: { autoDrain: false, inboxDecayDays: 2 } },
			warnings: [],
		});
	});

	test("the state of all projects: main then the projects, each task with its project and parley", async () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const inOrda = capture(orda, "in orda");
		const inMain = capture(open("main"), "in main");

		writeParley(parleyOf("orda-mobile"));
		vi.setSystemTime(T0 + 1_000);

		expect(await readState(new FakeWorkflows())).toEqual({
			projects: ["main", "orda"],
			tasks: [
				{
					...newParleyTask("orda-mobile", T0 + 1_000),
					project: "main",
					parley: parleyOf("orda-mobile"),
					run: null,
					merge: null,
				},
				{ ...inMain, project: "main", parley: null, run: null, merge: null },
				{ ...inOrda, project: "orda", parley: null, run: null, merge: null },
			],
			settings: { main: { autoDrain: false, inboxDecayDays: 7 }, orda: { autoDrain: false, inboxDecayDays: 2 } },
			warnings: [],
		});
	});

	test("the state read runs decay at the time of the read", async () => {
		const orda = open();

		setSettings(orda, { inboxDecayDays: 2 });

		const task = capture(orda);

		vi.setSystemTime(T0 + 2 * DAY);

		expect((await readState(new FakeWorkflows())).tasks).toEqual([
			{
				...task,
				stage: "backlog",
				reason: null,
				parked: "decay",
				updatedAt: T0 + 2 * DAY,
				project: "orda",
				parley: null,
				run: null,
				merge: null,
			},
		]);
	});

	test("the state of an unknown project gives ProjectNotFound", async () => {
		await expect(readState(new FakeWorkflows(), "nope")).rejects.toBeInstanceOf(ProjectNotFound);
	});
});
