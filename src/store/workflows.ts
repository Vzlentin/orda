/**
 * The workflows port: the operations on the runs that Orda uses. The real port reads the runs through
 * `@vzlentin/workflows/runs`, read-only, and starts and prunes runs with the `workflows` command of that package as a
 * child process. It is the only Orda code that imports the runtime of `@vzlentin/workflows`. Tests pass a fake port.
 * `setWorkflowsEntry` points harness at the workflows entry of that package, for the hosts that the server starts.
 */
import { setEntry } from "@vzlentin/harness/entries";
import { projectDir } from "@vzlentin/harness/projects";
import { HARNESS_PROJECT } from "@vzlentin/harness/protocol";
import {
	cliArgs,
	ENTRY,
	type ListedRun,
	type Output,
	outcomeOf,
	projectRuns,
	type RunTask,
	readRun,
	runCli,
	savedRun,
} from "@vzlentin/workflows/runs";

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
	/**
	 * Starts a background `ship` run of the work item `item` in the directory of `project`, and gives its run ID once
	 * the host has the task of the run.
	 */
	readonly startShip: (project: string, item: string) => Promise<string>;
	/** Removes the worktree and the branch of the ended run `runId` of `project`, whose repository is `repository`. */
	readonly pruneRun: (project: string, runId: string, repository: string) => Promise<void>;
};

export const workflowsPort: WorkflowsPort = {
	projectRuns,
	runResult: async (runId) =>
		(await readRun(await savedRun(runId, "syncRuns"), false, "sync")).task.state.outcome?.result,
	startShip: async (project, item) => {
		// With no positional argument, `workflows ship` reads the work item from stdin.
		const outcome = outcomeOf(
			await workflows(cliArgs({ name: "ship", background: true }), projectDir(project), project, item),
		);

		if (outcome.status !== "started") {
			throw new Error(`workflows ship: run ${outcome.runId} is ${outcome.status}, expected started`);
		}

		return outcome.runId;
	},
	pruneRun: async (project, runId, repository) => {
		const output = await workflows(["prune", runId, "--yes"], repository, project, undefined);

		if (output.code !== 0) {
			throw new Error(output.stderr.join(" ") || `workflows prune ${runId} --yes exited with ${output.code}`);
		}
	},
};

/**
 * Sets the `workflows` entry of harness's `entries.json` to the `dist/entry.js` of the `@vzlentin/workflows` that Orda
 * imports, so that a host that the inspect view or a drain starts loads it.
 */
export function setWorkflowsEntry(): void {
	setEntry("workflows", ENTRY);
}

/** Runs the `workflows` command with `args` in `cwd`, with Orda's environment and `HARNESS_PROJECT` set to `project`. */
function workflows(args: readonly string[], cwd: string, project: string, stdin: string | undefined): Promise<Output> {
	return runCli(args, cwd, {
		env: { ...process.env, [HARNESS_PROJECT]: project },
		stdin,
		signal: undefined,
		stdout: () => {},
		stderr: () => {},
	});
}
