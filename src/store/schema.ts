/**
 * The schema of `orda.sqlite`: the value lists of a task, the TypeBox schemas of a task, of the settings and of the merge
 * summary of a task, and the SQL of the tables, with every CHECK. Each list is defined here once. The TypeBox schemas,
 * the types and the SQL CHECK lists come from it. This file imports only TypeBox, so the page can build its schemas on
 * it.
 */
import { type Static, type TNull, type TSchema, type TUnion, Type } from "typebox";

/** The schema version in `PRAGMA user_version`. A new file has version 0. */
export const SCHEMA_VERSION = 1;

/** The stages of a task, in the order of the list. */
export const STAGES = ["inbox", "backlog", "ready", "running", "done"] as const;

export const Stage = Type.Enum(STAGES);

export type Stage = Static<typeof Stage>;

/** Why a task is in the inbox. */
export const REASONS = ["todo", "parley", "waiting", "to-merge", "failed"] as const;

export const Reason = Type.Enum(REASONS);

export type Reason = Static<typeof Reason>;

/** Who made a task. */
export const ORIGINS = ["user", "agent", "parley", "run"] as const;

export const Origin = Type.Enum(ORIGINS);

export type Origin = Static<typeof Origin>;

/** Why a task is in the backlog: a move, or decay out of the inbox. */
export const PARKED = ["move", "decay"] as const;

export const Parked = Type.Enum(PARKED);

export type Parked = Static<typeof Parked>;

/** The stage where a task has a reason. */
const INBOX = "inbox" satisfies Stage;

/** The stage where a task has a `parked` value. */
const BACKLOG = "backlog" satisfies Stage;

/** The stages where a task has no reason and no `parked` value. */
export const PLAIN_STAGES = ["ready", "running", "done"] as const satisfies readonly Stage[];

export const PlainStage = Type.Enum(PLAIN_STAGES);

export type PlainStage = Static<typeof PlainStage>;

/** The place of a task, as the columns `stage`, `reason` and `parked` hold it. The two pair CHECKs hold it in SQL. */
export const PlaceColumns = Type.Union([
	Type.Object({ stage: Type.Literal(INBOX), reason: Reason, parked: Type.Null() }),
	Type.Object({ stage: Type.Literal(BACKLOG), reason: Type.Null(), parked: Parked }),
	Type.Object({ stage: PlainStage, reason: Type.Null(), parked: Type.Null() }),
]);

export type PlaceColumns = Static<typeof PlaceColumns>;

/** The columns of a task other than its place. */
export const TaskFields = Type.Object({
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
});

/** A task as the store gives it. `reason` and `parked` are `null` outside their stage. */
export const Task = Type.Intersect([TaskFields, PlaceColumns]);

export type Task = Static<typeof Task>;

/** `autoDrain` starts the run of a task that moves to ready. `inboxDecayDays = 0` turns decay off. */
export const Settings = Type.Object(
	{ autoDrain: Type.Boolean(), inboxDecayDays: Type.Integer({ minimum: 0, maximum: 365 }) },
	{ additionalProperties: false },
);

export type Settings = Static<typeof Settings>;

/**
 * What the merge pane shows of a `to-merge` task: the base branch, and the `git diff --shortstat` line of the branch
 * against it (empty when the branch changes nothing), or `null` when it is not known.
 */
export const MergeSummary = Type.Object({ base: Type.String(), diffStat: nullable(Type.String()) });

export type MergeSummary = Static<typeof MergeSummary>;

/** The SQL of the tables of a new file. `CREATE TABLE` fails on a file that has them, which is not an Orda file. */
export const SCHEMA_SQL = `
CREATE TABLE tasks (
	id TEXT PRIMARY KEY,
	title TEXT NOT NULL,
	body TEXT NOT NULL DEFAULT '',
	stage TEXT NOT NULL CHECK (stage IN (${sqlList(STAGES)})),
	reason TEXT CHECK (reason IN (${sqlList(REASONS)})),
	parked TEXT CHECK (parked IN (${sqlList(PARKED)})),
	origin TEXT NOT NULL CHECK (origin IN (${sqlList(ORIGINS)})),
	parley_slug TEXT UNIQUE,
	run_id TEXT UNIQUE,
	run_status TEXT,
	branch TEXT,
	head TEXT,
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	CHECK ((stage = '${INBOX}') = (reason IS NOT NULL)),
	CHECK ((stage = '${BACKLOG}') = (parked IS NOT NULL))
);
CREATE TABLE settings (
	key TEXT PRIMARY KEY,
	value_json TEXT NOT NULL
);
`;

/** The SQL list of `values`, which are lowercase words with hyphens, so they need no escape. */
function sqlList(values: readonly string[]): string {
	return values.map((value) => `'${value}'`).join(", ");
}

/** `schema` or `null`. */
export function nullable<T extends TSchema>(schema: T): TUnion<[T, TNull]> {
	return Type.Union([schema, Type.Null()]);
}
