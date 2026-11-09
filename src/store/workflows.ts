/**
 * The workflows port: the operations on the runs that Orda uses. The real port reads the runs through
 * `@vzlentin/workflows/runs`, read-only, and starts, stops, resumes and prunes runs with the `workflows` command of that
 * package as a child process. It is the only Orda code that imports the runtime of `@vzlentin/workflows`. Tests pass a
 * fake port. `setWorkflowsEntry` points harness at the workflows entry of that package, for the hosts that the server
 * starts.
 */
import { setEntry } from "@vzlentin/harness/entries";
import { projectDir } from "@vzlentin/harness/projects";
import { HARNESS_PROJECT } from "@vzlentin/harness/protocol";
import {
	cliArgs,
	ENTRY,
	GONE_EXIT,
	GoneRun,
	type ListedRun,
	type Output,
	outcomeOf,
	projectRuns,
	type RunStatus,
	type RunTask,
	readRun,
	runCli,
	type SavedRun,
	savedRun,
	shownLines,
} from "@vzlentin/workflows/runs";
import { Conflict, NotFound } from "./database.ts";

/** The result of a run that ended, as its task outcome gives it, or `undefined` when the outcome has none. */
export type RunResult = NonNullable<RunTask["state"]["outcome"]>["result"];

/** A line of `workflows show`, with the conversation of its agent, or `null` when the line has no agent. */
export type RunLine = { text: string; conversation: number | null };

/**
 * A run as `workflows show` gives it: its project, its workflow, its title, its shown status and its run status,
 * whether it ended and whether `resume` continues it, the question of a run that waits for an answer, the report lines
 * or the error of a run that ended, and its lines as `shownLines` gives them: the head line, the steps (or the calls of
 * a run with no steps), then the footer lines. An absent value is `null`.
 */
export type RunView = {
	runId: string;
	project: string;
	workflow: string;
	title: string;
	status: string;
	runStatus: RunStatus;
	ended: boolean;
	resumable: boolean;
	question: string | null;
	end: { report: string[] } | { error: string } | null;
	lines: RunLine[];
};

/** The run does not exist: it has no run directory, or no task in its host store, so that a route can give 404. */
export class RunNotFound extends NotFound {
	constructor(message: string, options?: ErrorOptions) {
		super(message, options);
		this.name = "RunNotFound";
	}
}

export type WorkflowsPort = {
	/**
	 * The root runs of `project` that have a run directory, newest run ID first, with the runs that have no task as
	 * `unstarted`. A project with no host store has no runs.
	 */
	readonly projectRuns: (project: string) => Promise<readonly ListedRun[]>;
	/** The result of the run `runId`, from the task outcome that `readRun` gives for `savedRun`. */
	readonly runResult: (runId: string) => Promise<RunResult>;
	/** The view of the run `runId`, from `readRun` with its call records. It throws `RunNotFound` for a gone run. */
	readonly runView: (runId: string) => Promise<RunView>;
	/**
	 * Starts a background `ship` run of the work item `item` in the directory of `project`, and gives its run ID once
	 * the host has the task of the run.
	 */
	readonly startShip: (project: string, item: string) => Promise<string>;
	/** Stops the run `runId` with `workflows stop`, as `checkRunCommand` checks it. */
	readonly stopRun: (runId: string) => Promise<void>;
	/**
	 * Resumes the run `runId` in the background with `workflows resume`, with `answer` for a run that waits for one, as
	 * `checkRunCommand` checks it.
	 */
	readonly resumeRun: (runId: string, answer: string | undefined) => Promise<void>;
	/** Removes the worktree and the branch of the ended run `runId` of `project`, whose repository is `repository`. */
	readonly pruneRun: (project: string, runId: string, repository: string) => Promise<void>;
};

export const workflowsPort: WorkflowsPort = {
	projectRuns,
	runResult: async (runId) =>
		(await readRun(await savedRun(runId, "syncRuns"), false, "sync")).task.state.outcome?.result,
	runView: (runId) => found(async () => viewOf(await savedRun(runId, "runView"))),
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
	stopRun: (runId) => runCommand(runId, "stopRun", ["stop", runId]),
	// The `=` form keeps an answer that starts with `-`, or that is `--json`, as the value of `--answer`.
	resumeRun: (runId, answer) =>
		runCommand(runId, "resumeRun", [
			"resume",
			runId,
			...(answer === undefined ? [] : [`--answer=${answer}`]),
			"--background",
		]),
	pruneRun: async (project, runId, repository) => {
		const args = ["prune", runId, "--yes"];
		const output = await workflows(args, repository, project, undefined);

		if (output.code !== 0) throw new Error(failureText(args, output));
	},
};

/**
 * Checks the output of the `workflows` command `args` on a run: exit code `0` succeeds, `GONE_EXIT` (a gone run) throws
 * `RunNotFound`, and any other code throws `Conflict`, each with the text of `failureText`.
 */
export function checkRunCommand(args: readonly string[], output: Output): void {
	if (output.code === 0) return;

	const text = failureText(args, output);

	if (output.code === GONE_EXIT) throw new RunNotFound(text);

	throw new Conflict(text);
}

/**
 * Sets the `workflows` entry of harness's `entries.json` to the `dist/entry.js` of the `@vzlentin/workflows` that Orda
 * imports, so that a host that the inspect view or a drain starts loads it.
 */
export function setWorkflowsEntry(): void {
	setEntry("workflows", ENTRY);
}

/** The view of the saved run `run`, as `workflows show` reads it, with the call records, so that a line gets its agent. */
async function viewOf(run: SavedRun): Promise<RunView> {
	const read = await readRun(run, true, "be shown");

	return {
		runId: run.id,
		project: run.project,
		workflow: read.input.name,
		title: read.title,
		status: read.status,
		runStatus: read.run,
		ended: read.ended,
		resumable: read.resumable,
		question: read.question ?? null,
		end: read.end ?? null,
		lines: shownLines(read, Date.now()).map(({ text, conversation }) => ({ text, conversation: conversation ?? null })),
	};
}

/** The result of `read`, which throws `RunNotFound` in place of the `GoneRun` of a gone run. */
async function found<T>(read: () => Promise<T>): Promise<T> {
	try {
		return await read();
	} catch (cause) {
		if (cause instanceof GoneRun) throw new RunNotFound(cause.message, { cause });

		throw cause;
	}
}

/**
 * Runs the `workflows` command `args` on the run `runId` in the directory of the project of the run, and checks it with
 * `checkRunCommand`. A run with no run directory throws `RunNotFound` before the command. `usage` names the operation
 * in the error of a run ID that is a path.
 */
async function runCommand(runId: string, usage: string, args: readonly string[]): Promise<void> {
	const { project } = await found(() => savedRun(runId, usage));

	checkRunCommand(args, await workflows(args, projectDir(project), project, undefined));
}

/** The error text of the `workflows` command `args` that failed: its stderr lines, joined by a space, else its exit code. */
function failureText(args: readonly string[], output: Output): string {
	return output.stderr.join(" ") || `workflows ${args.join(" ")} exited with ${output.code}`;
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
