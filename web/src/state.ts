/**
 * The frames of `GET /api/state/stream`: the parts of the state that the page reads, checked as they arrive. The frame
 * schemas pick their fields from the store schemas, so a task keeps the columns and the places of the store.
 */
import { type Static, Type } from "typebox";
import { Value } from "typebox/value";
import { PlaceColumns, Settings, TaskFields } from "../../src/store/schema.ts";

const FrameTask = Type.Intersect([
	Type.Pick(TaskFields, ["id", "title", "createdAt"]),
	Type.Object({ project: Type.String() }),
	PlaceColumns,
]);

const FrameSettings = Type.Pick(Settings, ["inboxDecayDays"]);

const Frame = Type.Object({
	projects: Type.Array(Type.String()),
	tasks: Type.Array(FrameTask),
	settings: Type.Record(Type.String(), FrameSettings),
});

type FrameSettings = Static<typeof FrameSettings>;

/** A project of the state with its settings. */
export type PageProject = FrameSettings & { name: string };

/** A task of the state with the settings of its project. */
export type PageTask = Static<typeof FrameTask> & FrameSettings;

export type PageState = { projects: PageProject[]; tasks: PageTask[] };

/**
 * The state in the frame `data`, or `null` when it is not JSON, the schema refuses it, or a project or the project of a
 * task has no settings.
 */
export function parseState(data: string): PageState | null {
	let frame: unknown;

	try {
		frame = JSON.parse(data);
	} catch {
		return null;
	}

	if (!Value.Check(Frame, frame)) return null;

	const settings = new Map(Object.entries(frame.settings));
	const projects: PageProject[] = [];
	const tasks: PageTask[] = [];

	for (const name of frame.projects) {
		const found = settings.get(name);

		if (found === undefined) return null;

		projects.push({ name, inboxDecayDays: found.inboxDecayDays });
	}

	for (const task of frame.tasks) {
		const found = settings.get(task.project);

		if (found === undefined) return null;

		tasks.push({ ...task, inboxDecayDays: found.inboxDecayDays });
	}

	return { projects, tasks };
}
