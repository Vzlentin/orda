/**
 * The project filter of the page: which tasks show, the counts of the top bar, the agent of the center pane, and the
 * bodies of the top bar routes. `all` takes every project.
 */
import type { Stage } from "../../src/store/schema.ts";
import type { PageState, StateTask } from "./state.ts";

export const ALL = "all";

/** Whether `task` belongs to the filter `filter`. */
export function inFilter(task: StateTask, filter: string): boolean {
	return filter === ALL || task.project === filter;
}

/** The tasks of the stage `stage` in the filter `filter`, in the order of the state. */
export function inStage(tasks: readonly StateTask[], stage: Stage, filter: string): StateTask[] {
	return tasks.filter((task) => task.stage === stage && inFilter(task, filter));
}

/**
 * The project whose agent the center pane shows: the filtered project, else the project of the selected task, else
 * `main`.
 */
export function agentTarget(filter: string, selected: StateTask | undefined): string {
	if (filter !== ALL) return filter;

	return selected?.project ?? "main";
}

/** Whether Auto-drain is on for the filter: for its project, or for every project with `all`. */
export function autoDrainOn(state: PageState, filter: string): boolean {
	const projects = filter === ALL ? state.projects : [filter];

	return projects.length > 0 && projects.every((project) => state.settings[project]?.autoDrain === true);
}

export type AutoDrainBody = { project?: string; autoDrain: boolean };

/** The body of `PATCH /api/settings` that sets Auto-drain to `on` for the filter. */
export function autoDrainBody(filter: string, on: boolean): AutoDrainBody {
	return filter === ALL ? { autoDrain: on } : { project: filter, autoDrain: on };
}

export type QueueBody = { project?: string };

/** The body of `POST /api/queue/run` for Run ready queue: the filtered project, or every project with `all`. */
export function queueBody(filter: string): QueueBody {
	return filter === ALL ? {} : { project: filter };
}
