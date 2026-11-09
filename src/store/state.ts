/**
 * The state read, the one place where the CLI and the server read the tasks. For each project, it runs decay, then the
 * parley sync, then reads the tasks and the settings.
 */
import { MAIN_PROJECT, readProjects } from "@vzlentin/harness/projects";
import type { Parley } from "../parley/check.ts";
import { listParleys } from "../parley/files.ts";
import { openStore } from "./database.ts";
import { syncParleys } from "./parleys.ts";
import { getSettings, type Settings } from "./settings.ts";
import { decay, listTasks, type Task } from "./tasks.ts";

/** A task of the state, with its project, and its parley as the file gives it (`null` with no slug or no valid file). */
export type StateTask = Task & { project: string; parley: Parley | null };

/** The projects that the read covers, in order, their tasks in that order, their settings, and the parley warnings. */
export type State = {
	projects: string[];
	tasks: StateTask[];
	settings: Record<string, Settings>;
	warnings: string[];
};

/**
 * The state of `project`, or of `main` and then each project of `readProjects()`. It lists the parley files one time,
 * and gives one warning line for each file that the list skips. The tasks of each project come in `listTasks` order. An
 * unknown project throws `ProjectNotFound`.
 */
export function readState(project?: string): State {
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

			for (const task of listTasks(store)) {
				const parley = task.parleySlug === null ? undefined : bySlug.get(task.parleySlug);

				state.tasks.push({ ...task, project: name, parley: parley ?? null });
			}

			state.settings[name] = getSettings(store);
		} finally {
			store.db.close();
		}
	}

	return state;
}
