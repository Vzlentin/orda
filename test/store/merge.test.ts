import type { ListedRun } from "@vzlentin/workflows/runs";
import { describe, expect, test, vi } from "vite-plus/test";
import { Conflict, type Store } from "../../src/store/database.ts";
import { merge } from "../../src/store/merge.ts";
import { syncRuns } from "../../src/store/runs.ts";
import { readState } from "../../src/store/state.ts";
import type { Task } from "../../src/store/schema.ts";
import { listTasks, TaskNotFound } from "../../src/store/tasks.ts";
import {
	capture,
	commit,
	type FakeWorkflows,
	gitIn,
	listed,
	open,
	ordaRuns,
	rejectionOf,
	repositoryOf,
	SHIPPED,
	T0,
	taskOf,
	useTempState,
} from "./helpers.ts";

useTempState();

/** A store with the to-merge task of the done run `run-1`, whose result has the branch `ship/tab-bar`. */
async function toMerge(repository: string): Promise<{ store: Store; task: Task; fake: FakeWorkflows }> {
	const store = open();
	const fake = ordaRuns({ ...listed("run-1", "done"), repository });

	fake.results.set("run-1", SHIPPED);
	await syncRuns(store, fake);

	const task = listTasks(store).find((candidate) => candidate.runId === "run-1");

	if (task === undefined) throw new Error("no task for run-1");

	return { store, task, fake };
}

describe("merge", () => {
	test("a merge fast-forwards main to the branch, then prunes the run, then moves the task to done", async () => {
		const repository = repositoryOf();
		const { store, task, fake } = await toMerge(repository);
		const head = gitIn(repository, "rev-parse", "ship/tab-bar");
		let atPrune = "";

		fake.beforePrune = async () => {
			atPrune = gitIn(repository, "rev-parse", "main");
		};

		vi.setSystemTime(T0 + 1_000);

		const done = { ...task, stage: "done", reason: null, updatedAt: T0 + 1_000 };

		expect(await merge("orda", task.id, fake)).toEqual(done);
		expect(taskOf(store, task.id)).toEqual(done);
		expect(gitIn(repository, "rev-parse", "main")).toBe(head);
		expect(atPrune).toBe(head);
		expect(fake.prunes).toEqual([{ project: "orda", runId: "run-1", repository }]);
	});

	test("a branch that is not a fast-forward gives Conflict with the Git message, and nothing changes", async () => {
		const repository = repositoryOf();

		commit(repository, "other.md");

		const { store, task, fake } = await toMerge(repository);
		const main = gitIn(repository, "rev-parse", "main");
		const error = await rejectionOf(merge("orda", task.id, fake));

		expect(error).toBeInstanceOf(Conflict);
		expect(error.message).toBe("git merge --ff-only ship/tab-bar: fatal: Not possible to fast-forward, aborting.");
		expect(taskOf(store, task.id)).toEqual(task);
		expect(gitIn(repository, "rev-parse", "main")).toBe(main);
		expect(fake.prunes).toEqual([]);
	});

	test("a repository on another branch gives Conflict with both branches, and nothing changes", async () => {
		const repository = repositoryOf();

		gitIn(repository, "switch", "-q", "-c", "other");

		const { store, task, fake } = await toMerge(repository);
		const other = gitIn(repository, "rev-parse", "other");
		const error = await rejectionOf(merge("orda", task.id, fake));

		expect(error).toBeInstanceOf(Conflict);
		expect(error.message).toBe(`merge: ${repository} is on other, not on the base branch main`);
		expect(taskOf(store, task.id)).toEqual(task);
		expect(gitIn(repository, "rev-parse", "other")).toBe(other);
		expect(gitIn(repository, "rev-parse", "main")).toBe(other);
		expect(fake.prunes).toEqual([]);
	});

	test("a task with no branch to merge gives Conflict", async () => {
		const { store, fake } = await toMerge(repositoryOf());
		const own = capture(store);
		const error = await rejectionOf(merge("orda", own.id, fake));

		expect(error).toBeInstanceOf(Conflict);
		expect(error.message).toBe(`merge: orda: task ${JSON.stringify(own.id)} has no branch to merge`);
		expect(taskOf(store, own.id)).toEqual(own);
	});

	test.each<[string, ListedRun[]]>([
		["is not listed", []],
		["has no repository", [listed("run-1", "done")]],
	])("a to-merge task whose run %s gives Conflict, and nothing changes", async (_, runs) => {
		const { store, task, fake } = await toMerge(repositoryOf());

		fake.runs.set("orda", runs);

		const error = await rejectionOf(merge("orda", task.id, fake));

		expect(error).toBeInstanceOf(Conflict);
		expect(error.message).toBe("merge: orda: run run-1 has no listed repository");
		expect(taskOf(store, task.id)).toEqual(task);
		expect(fake.prunes).toEqual([]);
	});

	test("an unknown task gives TaskNotFound", async () => {
		const error = await rejectionOf(merge("orda", "nope", ordaRuns()));

		expect(error).toBeInstanceOf(TaskNotFound);
		expect(error.message).toBe('orda: no task "nope"');
	});

	test("a failed prune gives its own error, the task stays to-merge, and a second merge moves it to done", async () => {
		const repository = repositoryOf();
		const { store, task, fake } = await toMerge(repository);

		fake.beforePrune = async () => {
			throw new Error("workflows: cannot prune run-1: the worktree has changes");
		};

		const error = await rejectionOf(merge("orda", task.id, fake));

		expect(error).not.toBeInstanceOf(Conflict);
		expect(error.message).toBe("workflows: cannot prune run-1: the worktree has changes");
		expect(taskOf(store, task.id)).toEqual(task);
		expect(gitIn(repository, "rev-parse", "main")).toBe(gitIn(repository, "rev-parse", "ship/tab-bar"));

		fake.beforePrune = async () => {};

		expect(await merge("orda", task.id, fake)).toMatchObject({ stage: "done", reason: null });
		expect(fake.prunes).toHaveLength(2);
	});
});

describe("merge summary", () => {
	test("the state gives the diff stat of a to-merge branch against main, and null for a branch that is not there", async () => {
		const repository = repositoryOf();
		const fake = ordaRuns({ ...listed("run-2", "done"), repository }, { ...listed("run-1", "done"), repository });

		fake.results.set("run-2", { branch: "ship/nope" });
		fake.results.set("run-1", SHIPPED);

		expect((await readState(fake, "orda")).tasks.map((task) => [task.runId, task.merge])).toEqual([
			["run-2", { base: "main", diffStat: null }],
			["run-1", { base: "main", diffStat: "1 file changed, 1 insertion(+)" }],
		]);
	});
});
