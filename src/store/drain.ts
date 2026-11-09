/** The drain: it starts the runs of the ready tasks of a project, or of every project. */
import { Type } from "typebox";
import { Value } from "typebox/value";
import { schemaError } from "../parley/check.ts";
import { allProjects, Conflict, openStore, type Store } from "./database.ts";
import { listTasks, readTask, type Started, startRuns } from "./tasks.ts";
import type { WorkflowsPort } from "./workflows.ts";

/** The given `taskIds` of a drain, in an object so that an error has the path `taskIds`. */
const DrainIds = Type.Object({ taskIds: Type.Array(Type.String()) });

/**
 * Starts the runs of the tasks in `ready` of `project` with `startRuns`, and gives the started runs. With no `taskIds`,
 * it takes every task in `ready`, in `listTasks` order. With `taskIds`, it takes these tasks in their order, each ID
 * once, and checks every ID before any start: an unknown ID throws `TaskNotFound`, and a task that is not in `ready`
 * throws `Conflict`.
 */
export async function drain(project: string, port: WorkflowsPort, taskIds?: readonly string[]): Promise<Started[]> {
	if (taskIds !== undefined && !Value.Check(DrainIds, { taskIds })) {
		throw new Error(`drain: ${schemaError(DrainIds, Value.Errors(DrainIds, { taskIds }))}`);
	}

	const store = openStore(project);

	try {
		return await startRuns(store, drainedIds(store, taskIds), port);
	} finally {
		store.db.close();
	}
}

/** Drains each project of `allProjects()`, `main` first, and gives the started runs of all of them, in that order. */
export async function drainAll(port: WorkflowsPort): Promise<Started[]> {
	const started: Started[] = [];

	for (const project of allProjects()) started.push(...(await drain(project, port)));

	return started;
}

/** The IDs of the tasks that the drain takes, checked. */
function drainedIds(store: Store, taskIds: readonly string[] | undefined): string[] {
	if (taskIds === undefined) return listTasks(store, { stage: "ready" }).map((task) => task.id);

	const ids = [...new Set(taskIds)];

	for (const id of ids) {
		const { stage } = readTask(store, id);

		if (stage !== "ready") {
			throw new Conflict(`drain: ${store.project}: task ${JSON.stringify(id)} is in ${stage}, not in ready`);
		}
	}

	return ids;
}
