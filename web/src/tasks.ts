/**
 * What the page shows of a task and what it can do with it: its age, badge and note in the list, the mode of its
 * detail pane, its moves, the draft of its body, and the bodies of the task routes.
 */
import type { Settings, Stage } from "../../src/store/schema.ts";
import type { StateTask } from "./state.ts";

const DAY_MS = 86_400_000;

/** The decay days when no settings give them. It is the default of the store. */
const DEFAULT_DECAY_DAYS = 7;

/** The age of a task created at `createdAt`: `today`, else `<n>d`. */
export function ageText(createdAt: number, now: number): string {
	const days = Math.max(0, Math.floor((now - createdAt) / DAY_MS));

	return days === 0 ? "today" : `${days}d`;
}

/** The reason of an inbox task, `running` or `done` for those stages, else an empty string. */
export function badge(task: StateTask): string {
	if (task.reason !== null) return task.reason;

	if (task.stage === "running" || task.stage === "done") return task.stage;

	return "";
}

/** The inbox decay days of `project`, else those of `main`, else the default. */
export function decayDays(settings: Readonly<Record<string, Settings>>, project: string): number {
	return settings[project]?.inboxDecayDays ?? settings.main?.inboxDecayDays ?? DEFAULT_DECAY_DAYS;
}

/** Why a backlog task is there, or an empty string for a task of another stage. */
export function parkedNote(task: StateTask, settings: Readonly<Record<string, Settings>>): string {
	if (task.parked === "move") return "parked with b";

	if (task.parked === "decay") return `aged out of the inbox after ${decayDays(settings, task.project)} days`;

	return "";
}

/** The mode of the detail pane of a task. */
export type DetailMode = "todo" | "parley" | "run" | "merge";

/** The detail pane of `task`, from its stage and its reason: a parley, else a merge, else a run, else a todo. */
export function detailMode(task: StateTask): DetailMode {
	if (task.reason === "parley") return "parley";

	if (task.reason === "to-merge") return "merge";

	if (task.stage === "running" || task.reason === "waiting" || task.reason === "failed") return "run";

	return "todo";
}

/** Whether the row of `task` has a checkbox: a todo with no run. */
export function hasCheckbox(task: StateTask): boolean {
	return detailMode(task) === "todo" && task.runId === null;
}

/** The stage that a click on the checkbox of `task` moves it to: back to the inbox from done, else done. */
export function checkboxStage(task: StateTask): Stage {
	return task.stage === "done" ? "inbox" : "done";
}

/** A button of the todo pane: its label, its stage, and its key, if it has one. */
export type Move = { label: string; stage: Stage; key: string | null };

/**
 * The buttons of the todo pane of `task`: Done (`x`) out of done, Park (`b`) in the inbox, To inbox from the backlog,
 * and Ready (`r`) out of ready and done.
 */
export function moves(task: StateTask): Move[] {
	const all: [boolean, Move][] = [
		[task.stage !== "done", { label: "Done", stage: "done", key: "x" }],
		[task.stage === "inbox", { label: "Park", stage: "backlog", key: "b" }],
		[task.stage === "backlog", { label: "To inbox", stage: "inbox", key: null }],
		[task.stage !== "ready" && task.stage !== "done", { label: "Ready", stage: "ready", key: "r" }],
	];

	return all.flatMap(([shown, move]) => (shown ? [move] : []));
}

/** Whether the todo pane of `task` shows Ship now: a todo that is not done. */
export function canShip(task: StateTask): boolean {
	return task.stage !== "done";
}

export type CaptureBody = { project: string; title: string };

/** The body of `POST /api/tasks` for a capture of `title` into `project`, or `null` for a blank title. */
export function captureBody(project: string, title: string): CaptureBody | null {
	const trimmed = title.trim();

	return trimmed === "" ? null : { project, title: trimmed };
}

export type ShipQueueBody = { project: string; taskIds: string[] };

/** The body of `PATCH /api/tasks/<project>/<id>` for a move, a save, or a save and a move in one call. */
export type TaskPatchBody = { stage: Stage } | { body: string } | { body: string; stage: Stage };

/**
 * The body of `POST /api/queue/run` that Ship now sends after its move to ready, or `null` when the move reply is not
 * in `ready`: Auto-drain started the run already.
 */
export function shipQueueBody(reply: { id: string; stage: Stage }, project: string): ShipQueueBody | null {
	return reply.stage === "ready" ? { project, taskIds: [reply.id] } : null;
}

/** The text of the body editor for one task. */
export type Draft = { taskId: string; text: string };

/** The draft of `task`: `draft` while it is the draft of `task`, else the body of `task`. */
export function keepDraft(draft: Draft | null, task: StateTask): Draft {
	return draft?.taskId === task.id ? draft : { taskId: task.id, text: task.body };
}

/** The body of `PATCH /api/tasks/<project>/<id>` that saves `draft`, or `null` when it equals the body of `task`. */
export function saveBody(draft: Draft, task: StateTask): TaskPatchBody | null {
	return draft.taskId === task.id && draft.text !== task.body ? { body: draft.text } : null;
}

/**
 * The body of `PATCH /api/tasks/<project>/<id>` that moves `task` to `stage`. A move of a todo to ready carries its
 * draft, so that the server saves the body before the move, in the same call.
 */
export function stageBody(stage: Stage, task: StateTask, draft: Draft | null): TaskPatchBody {
	if (stage === "ready" && detailMode(task) === "todo" && draft?.taskId === task.id) return { body: draft.text, stage };

	return { stage };
}
