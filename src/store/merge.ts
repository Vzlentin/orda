/**
 * The merge of a finished branch: a fast-forward of the base branch in the repository of the run, then the prune of the
 * run. It never pushes.
 */
import { Conflict, withStore } from "./database.ts";
import { git } from "./git.ts";
import type { Task } from "./schema.ts";
import { moveTask, readTask } from "./tasks.ts";
import type { WorkflowsPort } from "./workflows.ts";

/**
 * The base branch of a ship run. The saved input and the result of a ship run do not keep its base, `--base` defaults
 * to `main`, the drain gives no `--base`, and `workflows prune` checks the merges against `origin/main`.
 */
export const SHIP_BASE = "main";

/**
 * What the merge pane shows of a `to-merge` task: the base branch, and the `git diff --shortstat` line of the branch
 * against it (empty when the branch changes nothing), or `null` when it is not known.
 */
export type MergeSummary = { base: string; diffStat: string | null };

/**
 * Merges the branch of the `to-merge` task `taskId` of `project` into `SHIP_BASE` with `git merge --ff-only`, in the
 * repository of its run as `port.projectRuns` lists it, then prunes the run, then moves the task to `done`, and gives
 * it. An unknown task throws `TaskNotFound`. A task that is not `to-merge` or has no branch or no run, a run with no
 * listed repository, a repository that is not on `SHIP_BASE`, and a merge that Git refuses throw `Conflict`, and
 * nothing changes. A failed prune throws its own error, and the task stays `to-merge`, so the merge can run again.
 */
export async function merge(project: string, taskId: string, port: WorkflowsPort): Promise<Task> {
	return withStore(project, async (store) => {
		const { reason, branch, runId } = readTask(store, taskId);

		if (reason !== "to-merge" || branch === null || runId === null) {
			throw new Conflict(`merge: ${project}: task ${JSON.stringify(taskId)} has no branch to merge`);
		}

		const run = (await port.projectRuns(project)).find((listed) => listed.runId === runId);
		const repository = run?.repository ?? null;

		if (repository === null) throw new Conflict(`merge: ${project}: run ${runId} has no listed repository`);

		const current = await git(repository, "rev-parse", "--abbrev-ref", "HEAD");

		if (current !== SHIP_BASE) {
			throw new Conflict(`merge: ${repository} is on ${current}, not on the base branch ${SHIP_BASE}`);
		}

		try {
			await git(repository, "merge", "--ff-only", branch);
		} catch (cause) {
			if (!(cause instanceof Error)) throw cause;

			throw new Conflict(cause.message, { cause });
		}

		await port.pruneRun(project, runId, repository);

		return await moveTask(store, taskId, "done", port);
	});
}

/**
 * The merge summary of `task`, whose run has the repository `repository`, or `null` for a task that is not `to-merge`.
 * The diff stat is `null` with no repository or no branch, and when Git fails.
 */
export async function mergeSummary(task: Task, repository: string | null): Promise<MergeSummary | null> {
	if (task.reason !== "to-merge") return null;

	if (repository === null || task.branch === null) return { base: SHIP_BASE, diffStat: null };

	try {
		return { base: SHIP_BASE, diffStat: await git(repository, "diff", "--shortstat", `${SHIP_BASE}...${task.branch}`) };
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		return { base: SHIP_BASE, diffStat: null };
	}
}
