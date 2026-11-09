/**
 * The parley sync: it places the parley files into the tasks. A parley belongs to the project whose task has its slug,
 * and a parley that no project links gets its task in `main`. The sync only reads the parley files.
 */
import { MAIN_PROJECT, readProjects } from "@vzlentin/harness/projects";
import type { Parley } from "../parley/check.ts";
import { openStore, type Store, writeTransaction } from "./database.ts";
import { autoDrain, createTask, listTasks, type Place, placeTask, type Task } from "./tasks.ts";
import type { WorkflowsPort } from "./workflows.ts";

/**
 * Syncs `parleys`, the checked list of the parley files, into the tasks of the project of `store`, in one write
 * transaction:
 * - In `main`, a parley that no project links gets a task: origin `parley`, the inbox with reason `parley`, its slug
 *   and its title.
 * - An inbox task with reason `todo` whose parley is open gets reason `parley`.
 * - An inbox task with reason `parley` whose parley is a contract moves to `ready`.
 *
 * Other tasks, and the tasks whose parley is not in `parleys`, do not change. A sync that finds nothing new writes
 * nothing. After the transaction, `autoDrain` with `port` takes the tasks that the sync moved to `ready`.
 */
export async function syncParleys(store: Store, parleys: readonly Parley[], port: WorkflowsPort): Promise<void> {
	const main = store.project === MAIN_PROJECT;
	const elsewhere = main ? otherLinks() : new Set<string>();

	const ready = writeTransaction(store.db, () => {
		const linked = new Map<string, Task>();
		const moved: string[] = [];

		for (const task of listTasks(store)) {
			if (task.parleySlug !== null) linked.set(task.parleySlug, task);
		}

		for (const parley of parleys) {
			let task = linked.get(parley.slug);

			if (task === undefined && main && !elsewhere.has(parley.slug)) {
				task = createTask(store, {
					title: parley.title,
					origin: "parley",
					place: { stage: "inbox", reason: "parley" },
					parleySlug: parley.slug,
				});
			}

			if (task === undefined) continue;

			const place = syncedPlace(task, parley);

			if (place === undefined) continue;

			placeTask(store, task.id, place);

			if (place.stage === "ready") moved.push(task.id);
		}

		return moved;
	});

	await autoDrain(store, ready, port);
}

/**
 * The place that the sync gives `task` for its parley, or `undefined` when the task stays. A task has a reason only in
 * the inbox, so a task with a reason is in the inbox.
 */
function syncedPlace(task: Task, parley: Parley): Place | undefined {
	if (parley.status === "open" && task.reason === "todo") return { stage: "inbox", reason: "parley" };

	if (parley.status === "contract" && task.reason === "parley") return { stage: "ready" };

	return undefined;
}

/** The parley slugs that the tasks of each project of `readProjects()` link. */
function otherLinks(): Set<string> {
	const slugs = new Set<string>();

	for (const project of Object.keys(readProjects())) {
		const store = openStore(project);

		try {
			for (const task of listTasks(store)) {
				if (task.parleySlug !== null) slugs.add(task.parleySlug);
			}
		} finally {
			store.db.close();
		}
	}

	return slugs;
}
