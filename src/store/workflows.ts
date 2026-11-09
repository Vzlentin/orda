/**
 * The workflows port: the operations on the runs that Orda uses. The real port reads the runs through
 * `@vzlentin/workflows/runs`, read-only, and is the only Orda code that imports its runtime. Tests pass a fake port.
 */
import { type ListedRun, projectRuns, type RunTask, readRun, savedRun } from "@vzlentin/workflows/runs";

/** The result of a run that ended, as its task outcome gives it, or `undefined` when the outcome has none. */
export type RunResult = NonNullable<RunTask["state"]["outcome"]>["result"];

export type WorkflowsPort = {
	/**
	 * The root runs of `project` that have a run directory, newest run ID first, with the runs that have no task as
	 * `unstarted`. A project with no host store has no runs.
	 */
	readonly projectRuns: (project: string) => Promise<readonly ListedRun[]>;
	/** The result of the run `runId`, from the task outcome that `readRun` gives for `savedRun`. */
	readonly runResult: (runId: string) => Promise<RunResult>;
};

export const workflowsPort: WorkflowsPort = {
	projectRuns,
	runResult: async (runId) =>
		(await readRun(await savedRun(runId, "syncRuns"), false, "sync")).task.state.outcome?.result,
};
