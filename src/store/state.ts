/**
 * The state read, the one place where the CLI and the server read the tasks. For each project, it runs decay, then the
 * parley sync, then the run sync, then reads the tasks, their merge summaries and the settings.
 */
import type { ListedRun } from "@vzlentin/workflows/runs";
import type { Parley } from "../parley/check.ts";
import { listParleys } from "../parley/files.ts";
import { allProjects, openStore } from "./database.ts";
import { type MergeSummary, mergeSummary } from "./merge.ts";
import { syncParleys } from "./parleys.ts";
import { syncRuns } from "./runs.ts";
import { getSettings, type Settings } from "./settings.ts";
import { decay, listTasks, type Task } from "./tasks.ts";
import type { WorkflowsPort } from "./workflows.ts";

/** The summary of a run, as `projectRuns` lists it: `status` is the shown status, and `runStatus` the run status. */
export type RunSummary = {
	runId: string;
	workflow: string;
	title: string;
	status: string;
	runStatus: ListedRun["run"];
};

/**
 * A task of the state, with its project, its parley as the file gives it (`null` with no slug or no valid file), the
 * summary of its run (`null` with no run ID or a run that `projectRuns` does not list), and its merge summary (`null`
 * for a task that is not `to-merge`).
 */
export type StateTask = Task & {
	project: string;
	parley: Parley | null;
	run: RunSummary | null;
	merge: MergeSummary | null;
};

/** The projects that the read covers, in order, their tasks in that order, their settings, and the parley warnings. */
export type State = {
	projects: string[];
	tasks: StateTask[];
	settings: Record<string, Settings>;
	warnings: string[];
};

/**
 * The state of `project`, or of each project of `allProjects()`, with the runs that `port` reads and starts. It
 * lists the parley files one time, and gives one warning line for each file that the list skips. The tasks of each
 * project come in `listTasks` order. An unknown project throws `ProjectNotFound`.
 */
export async function readState(port: WorkflowsPort, project?: string): Promise<State> {
	const projects = project === undefined ? allProjects() : [project];
	const { parleys, warnings } = listParleys();
	const bySlug = new Map(parleys.map((parley) => [parley.slug, parley]));
	const now = Date.now();
	const state: State = { projects, tasks: [], settings: {}, warnings };

	for (const name of projects) {
		const store = openStore(name);

		try {
			decay(store, now);
			await syncParleys(store, parleys, port);

			const runs = await syncRuns(store, port);
			const byRun = new Map(runs.map((run) => [run.runId, run]));

			const tasks = listTasks(store).map(async (task): Promise<StateTask> => {
				const parley = task.parleySlug === null ? undefined : bySlug.get(task.parleySlug);
				const run = task.runId === null ? undefined : byRun.get(task.runId);
				const merge = await mergeSummary(task, run?.repository ?? null);

				return {
					...task,
					project: name,
					parley: parley ?? null,
					run: run === undefined ? null : summaryOf(run),
					merge,
				};
			});

			state.tasks.push(...(await Promise.all(tasks)));

			state.settings[name] = getSettings(store);
		} finally {
			store.db.close();
		}
	}

	return state;
}

function summaryOf(run: ListedRun): RunSummary {
	return { runId: run.runId, workflow: run.workflow, title: run.title, status: run.status, runStatus: run.run };
}
