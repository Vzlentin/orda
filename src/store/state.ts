/**
 * The state read, the one place where the CLI and the server read the tasks. For each project, it runs decay, then the
 * parley sync, then the run sync, then reads the tasks and the settings.
 */
import { MAIN_PROJECT, readProjects } from "@vzlentin/harness/projects";
import type { ListedRun } from "@vzlentin/workflows/runs";
import type { Parley } from "../parley/check.ts";
import { listParleys } from "../parley/files.ts";
import { openStore } from "./database.ts";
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
 * A task of the state, with its project, its parley as the file gives it (`null` with no slug or no valid file), and the
 * summary of its run (`null` with no run ID or a run that `projectRuns` does not list).
 */
export type StateTask = Task & { project: string; parley: Parley | null; run: RunSummary | null };

/** The projects that the read covers, in order, their tasks in that order, their settings, and the parley warnings. */
export type State = {
	projects: string[];
	tasks: StateTask[];
	settings: Record<string, Settings>;
	warnings: string[];
};

/**
 * The state of `project`, or of `main` and then each project of `readProjects()`, with the runs that `port` reads. It
 * lists the parley files one time, and gives one warning line for each file that the list skips. The tasks of each
 * project come in `listTasks` order. An unknown project throws `ProjectNotFound`.
 */
export async function readState(port: WorkflowsPort, project?: string): Promise<State> {
	const projects = project === undefined ? [MAIN_PROJECT, ...Object.keys(readProjects())] : [project];
	const { parleys, warnings } = listParleys();
	const bySlug = new Map(parleys.map((parley) => [parley.slug, parley]));
	const now = Date.now();
	const state: State = { projects, tasks: [], settings: {}, warnings };

	for (const name of projects) {
		const store = openStore(name);

		try {
			decay(store, now);
			syncParleys(store, parleys);

			const runs = await syncRuns(store, port);
			const byRun = new Map(runs.map((run) => [run.runId, summaryOf(run)]));

			for (const task of listTasks(store)) {
				const parley = task.parleySlug === null ? undefined : bySlug.get(task.parleySlug);
				const run = task.runId === null ? undefined : byRun.get(task.runId);

				state.tasks.push({ ...task, project: name, parley: parley ?? null, run: run ?? null });
			}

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
