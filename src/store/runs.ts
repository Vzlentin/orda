/**
 * The run sync: it places the root runs of a project into its tasks. It reads the runs only through the workflows
 * port, and reads the result of a run only when the status of the run changes.
 */
import type { ListedRun, RunStatus } from "@vzlentin/workflows/runs";
import { Type } from "typebox";
import { Value } from "typebox/value";
import { type Store, writeTransaction } from "./database.ts";
import type { Task } from "./schema.ts";
import { createTask, listTasks, type Place, placeRunTask, type RunColumns } from "./tasks.ts";
import type { RunResult, WorkflowsPort } from "./workflows.ts";

const ResultBranch = Type.Object({ branch: Type.String() });

const ResultHead = Type.Object({ head: Type.String() });

/** The branch and the head of the result of a `done` run, or `null` when the result has no string `branch`. */
type Merge = { branch: string; head: string | null } | null;

/**
 * A change that the sync plans for the task of `run`: the `runStatus` of the task at the first read (`undefined` with no
 * task), and the place and the run columns that the task gets.
 */
type RunChange = { run: ListedRun; from: Task["runStatus"] | undefined; place: Place; columns: RunColumns };

/**
 * Syncs the root runs of the project of `store` into its tasks, and gives the runs that `port.projectRuns` listed:
 * - A run with no task gets one: origin `run`, its run ID and its title, in the place of its status. The new tasks are
 *   created oldest run first. An `unstarted` run gets no task.
 * - A task changes only when the status of its run differs from its `runStatus`. Then it goes to the place of the
 *   status, and gets the status, and the branch and the head of the result of a `done` run (else `null`).
 *
 * The sync reads the result of a `done` run only when its task is new or has another `runStatus`. It reads the tasks,
 * then the runs and the results, then writes in one write transaction. A task that another sync created or changed
 * after the first read stays as it is, and the next sync places it. A sync that finds nothing new writes nothing.
 */
export async function syncRuns(store: Store, port: WorkflowsPort): Promise<readonly ListedRun[]> {
	// The tasks are read before the runs. A task whose `runStatus` differs in the write transaction was changed by a sync
	// that committed after this read, maybe with a newer list: this sync leaves it, and the next sync places it.
	const seen = runTasks(store);
	const runs = await port.projectRuns(store.project);
	const planned: RunChange[] = [];

	// `projectRuns` gives the newest run first, so the newest new task is created last, and lists first.
	for (const run of runs.toReversed()) {
		const from = seen.get(run.runId)?.runStatus;

		if (run.run === "unstarted" || from === run.run) continue;

		const merge = run.run === "done" ? mergeOf(await port.runResult(run.runId)) : null;
		const columns = { runStatus: run.run, branch: merge?.branch ?? null, head: merge?.head ?? null };

		planned.push({ run, from, place: runPlace(run.run, merge), columns });
	}

	writeTransaction(store.db, () => {
		const tasks = runTasks(store);

		for (const { run, from, place, columns } of planned) {
			const task = tasks.get(run.runId);

			if (task?.runStatus !== from) continue;

			const id = task?.id ?? createTask(store, { title: run.title, origin: "run", place, runId: run.runId }).id;

			placeRunTask(store, id, place, columns);
		}
	});

	return runs;
}

/** The place of a task whose run has the status `status`, with `merge` from the result of a `done` run. */
function runPlace(status: RunStatus, merge: Merge): Place {
	switch (status) {
		case "running":
		case "earlier-version":
		case "later-version":
			return { stage: "running" };
		case "waiting":
			return { stage: "inbox", reason: "waiting" };
		case "failed":
		case "aborted":
		case "orphaned":
			return { stage: "inbox", reason: "failed" };
		case "done":
			return merge === null ? { stage: "done" } : { stage: "inbox", reason: "to-merge" };
	}
}

/** The branch and the head of `result`, checked because the result is outside data. */
function mergeOf(result: RunResult): Merge {
	if (!Value.Check(ResultBranch, result)) return null;

	return { branch: result.branch, head: Value.Check(ResultHead, result) ? result.head : null };
}

/** The tasks of the project of `store` that have a run, by run ID. */
function runTasks(store: Store): Map<string, Task> {
	const tasks = new Map<string, Task>();

	for (const task of listTasks(store)) {
		if (task.runId !== null) tasks.set(task.runId, task);
	}

	return tasks;
}
