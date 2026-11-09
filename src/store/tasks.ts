/**
 * The tasks of a project and their lifecycle: create, move, edit, list and decay. A task has a reason if and only if it
 * is in the inbox, and a `parked` value if and only if it is in the backlog. `updated_at` changes only when a field
 * changes, and an operation that changes nothing writes nothing.
 */
import { randomUUID } from "node:crypto";
import type { SQLOutputValue } from "node:sqlite";
import { type Static, type TNull, type TSchema, type TUnion, Type } from "typebox";
import { Value } from "typebox/value";
import { schemaError } from "../parley/check.ts";
import { listParleys } from "../parley/files.ts";
import { NotFound, type Store, writeTransaction } from "./database.ts";
import { Origin, Parked, PlaceColumns, PlainStage, Reason, STAGES, Stage } from "./schema.ts";
import { getSettings } from "./settings.ts";

const DAY_MS = 86_400_000;

const NotBlank = Type.String({ pattern: "\\S" });

/** Where a task is: the inbox with a reason, the backlog with why it is there, or a plain stage. */
export const Place = Type.Union([
	Type.Object({ stage: Type.Literal("inbox"), reason: Reason }, { additionalProperties: false }),
	Type.Object({ stage: Type.Literal("backlog"), parked: Parked }, { additionalProperties: false }),
	Type.Object({ stage: PlainStage }, { additionalProperties: false }),
]);

export type Place = Static<typeof Place>;

/** A task as the store gives it. `reason` and `parked` are `null` outside their stage. */
export const Task = Type.Intersect([
	Type.Object({
		id: Type.String(),
		title: Type.String(),
		body: Type.String(),
		origin: Origin,
		parleySlug: nullable(Type.String()),
		runId: nullable(Type.String()),
		runStatus: nullable(Type.String()),
		branch: nullable(Type.String()),
		head: nullable(Type.String()),
		createdAt: Type.Integer(),
		updatedAt: Type.Integer(),
	}),
	PlaceColumns,
]);

export type Task = Static<typeof Task>;

/** The input of `createTask`. A capture by the user or the agent has the place `{ stage: "inbox", reason: "todo" }`. */
export const NewTask = Type.Object(
	{
		title: NotBlank,
		body: Type.Optional(Type.String()),
		origin: Origin,
		place: Place,
		parleySlug: Type.Optional(Type.String({ minLength: 1 })),
		runId: Type.Optional(Type.String({ minLength: 1 })),
	},
	{ additionalProperties: false },
);

export type NewTask = Static<typeof NewTask>;

/** The input of `editTask`: the fields to set. */
export const TaskChange = Type.Object(
	{ title: Type.Optional(NotBlank), body: Type.Optional(Type.String()) },
	{ additionalProperties: false },
);

export type TaskChange = Static<typeof TaskChange>;

/** The input of `listTasks`: only the tasks of `stage`, when it is given. */
export const TaskFilter = Type.Object({ stage: Type.Optional(Stage) }, { additionalProperties: false });

export type TaskFilter = Static<typeof TaskFilter>;

/** The run columns of a task: the run status that the last sync saw, and the branch and head of its result. */
export type RunColumns = { runStatus: string; branch: string | null; head: string | null };

/** The project has no task with the ID `id`. */
export class TaskNotFound extends NotFound {
	readonly project: string;
	readonly id: string;

	constructor(project: string, id: string) {
		super(`${project}: no task ${JSON.stringify(id)}`);
		this.name = "TaskNotFound";
		this.project = project;
		this.id = id;
	}
}

const SELECT_TASK = `SELECT id, title, body, stage, reason, parked, origin, parley_slug AS parleySlug, run_id AS runId,
	run_status AS runStatus, branch, head, created_at AS createdAt, updated_at AS updatedAt FROM tasks`;

const STAGE_ORDER = `CASE stage ${STAGES.map((stage, index) => `WHEN '${stage}' THEN ${index}`).join(" ")} END`;

const Time = Type.Integer({ minimum: 0 });

/** Creates a task with a random UUID, and gives it. */
export function createTask(store: Store, input: NewTask): Task {
	if (!Value.Check(NewTask, input)) {
		throw new Error(`createTask: ${schemaError(NewTask, Value.Errors(NewTask, input))}`);
	}

	const id = randomUUID();
	const now = Date.now();

	store.db
		.prepare(
			`INSERT INTO tasks (id, title, body, stage, reason, parked, origin, parley_slug, run_id, created_at, updated_at)
			VALUES (:id, :title, :body, :stage, :reason, :parked, :origin, :parleySlug, :runId, :now, :now)`,
		)
		.run({
			id,
			title: input.title,
			body: input.body ?? "",
			...columnsOf(input.place),
			origin: input.origin,
			parleySlug: input.parleySlug ?? null,
			runId: input.runId ?? null,
			now,
		});

	return readTask(store, id);
}

/**
 * Moves the task `id` to `stage`, and gives it. A move into the inbox sets `reason = 'parley'` for a task whose parley
 * is open in the list of the parley files, else `reason = 'todo'`. A move into the backlog sets `parked = 'move'`. A
 * move out of a stage clears its value. A move to the current stage writes nothing.
 */
export function moveTask(store: Store, id: string, stage: Stage): Task {
	if (!Value.Check(Stage, stage)) throw new Error(`moveTask: ${schemaError(Stage, Value.Errors(Stage, stage))}`);

	return writeTransaction(store.db, () => {
		const task = readTask(store, id);

		if (task.stage === stage) return task;

		return placeTask(store, id, movePlace(task, stage));
	});
}

/** Sets the place of the task `id`, and gives it. For the syncs, which hold the write transaction. */
export function placeTask(store: Store, id: string, place: Place): Task {
	store.db
		.prepare("UPDATE tasks SET stage = :stage, reason = :reason, parked = :parked, updated_at = :now WHERE id = :id")
		.run({ id, ...columnsOf(place), now: Date.now() });

	return readTask(store, id);
}

/**
 * Sets the place and the run columns of the task `id`, and gives it. For the run sync, which holds the write
 * transaction.
 */
export function placeRunTask(store: Store, id: string, place: Place, run: RunColumns): Task {
	store.db
		.prepare(
			`UPDATE tasks SET stage = :stage, reason = :reason, parked = :parked, run_status = :runStatus, branch = :branch,
			head = :head, updated_at = :now WHERE id = :id`,
		)
		.run({ id, ...columnsOf(place), ...run, now: Date.now() });

	return readTask(store, id);
}

/** Sets the fields of `change` on the task `id`, and gives it. A change that changes nothing writes nothing. */
export function editTask(store: Store, id: string, change: TaskChange): Task {
	if (!Value.Check(TaskChange, change)) {
		throw new Error(`editTask: ${schemaError(TaskChange, Value.Errors(TaskChange, change))}`);
	}

	return writeTransaction(store.db, () => {
		const task = readTask(store, id);
		const title = change.title ?? task.title;
		const body = change.body ?? task.body;

		if (title === task.title && body === task.body) return task;

		store.db
			.prepare("UPDATE tasks SET title = :title, body = :body, updated_at = :now WHERE id = :id")
			.run({ id, title, body, now: Date.now() });

		return readTask(store, id);
	});
}

/** The tasks in stage order (inbox first), the newest `created_at` first in each stage, then the newest row first. */
export function listTasks(store: Store, filter: TaskFilter = {}): Task[] {
	if (!Value.Check(TaskFilter, filter)) {
		throw new Error(`listTasks: ${schemaError(TaskFilter, Value.Errors(TaskFilter, filter))}`);
	}

	const rows = store.db
		.prepare(
			`${SELECT_TASK} WHERE :stage IS NULL OR stage = :stage ORDER BY ${STAGE_ORDER}, created_at DESC, rowid DESC`,
		)
		.all({ stage: filter.stage ?? null });

	return rows.map((row) => checkedTask(store, row));
}

/**
 * Moves to the backlog, with `parked = 'decay'` and `updated_at = now`, each todo task of the inbox with no parley and
 * no run whose `updated_at` is at least `inboxDecayDays` days before `now`. With `inboxDecayDays = 0`, nothing moves.
 */
export function decay(store: Store, now: number): void {
	if (!Value.Check(Time, now)) throw new Error(`decay: ${schemaError(Time, Value.Errors(Time, now))}`);

	const { inboxDecayDays } = getSettings(store);

	if (inboxDecayDays === 0) return;

	store.db
		.prepare(
			`UPDATE tasks SET stage = :stage, reason = :reason, parked = :parked, updated_at = :now
			WHERE stage = :inbox AND reason = :todo AND parley_slug IS NULL AND run_id IS NULL AND :now - updated_at >= :age`,
		)
		.run({
			...columnsOf({ stage: "backlog", parked: "decay" }),
			now,
			inbox: "inbox" satisfies Stage,
			todo: "todo" satisfies Reason,
			age: inboxDecayDays * DAY_MS,
		});
}

/** The place of `task` when it moves to `stage`. */
function movePlace(task: Task, stage: Stage): Place {
	if (stage === "inbox" && task.parleySlug !== null && parleyIsOpen(task.parleySlug)) {
		return { stage, reason: "parley" };
	}

	if (stage === "inbox") return { stage, reason: "todo" };

	if (stage === "backlog") return { stage, parked: "move" };

	return { stage };
}

/** The columns of `place`. Create, move and decay set the place of a task only through it. */
function columnsOf(place: Place): PlaceColumns {
	if (place.stage === "inbox") return { stage: place.stage, reason: place.reason, parked: null };

	if (place.stage === "backlog") return { stage: place.stage, reason: null, parked: place.parked };

	return { stage: place.stage, reason: null, parked: null };
}

/** Whether the list of the parley files has the parley `slug` with the status `open`. A gone or bad file is not open. */
function parleyIsOpen(slug: string): boolean {
	return listParleys().parleys.some((parley) => parley.slug === slug && parley.status === "open");
}

function readTask(store: Store, id: string): Task {
	const row = store.db.prepare(`${SELECT_TASK} WHERE id = ?`).get(id);

	if (row === undefined) throw new TaskNotFound(store.project, id);

	return checkedTask(store, row);
}

/** The task of a row, checked because the file is outside data. */
function checkedTask(store: Store, row: Record<string, SQLOutputValue>): Task {
	if (!Value.Check(Task, row)) {
		throw new Error(`${store.path}: tasks ${String(row.id)}: ${schemaError(Task, Value.Errors(Task, row))}`);
	}

	return row;
}

function nullable<T extends TSchema>(schema: T): TUnion<[T, TNull]> {
	return Type.Union([schema, Type.Null()]);
}
