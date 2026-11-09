/**
 * The frames of `GET /api/state/stream`: the parts of the state that the page reads, checked as they arrive. The frame
 * schemas build on the store schemas, so a task keeps the columns and the places of the store.
 */
import { type Static, Type } from "typebox";
import { Value } from "typebox/value";
import { Parley } from "../../src/parley/check.ts";
import { MergeSummary, nullable, PlaceColumns, Settings, TaskFields } from "../../src/store/schema.ts";

const StateTask = Type.Intersect([
	TaskFields,
	Type.Object({ project: Type.String(), parley: nullable(Parley), merge: nullable(MergeSummary) }),
	PlaceColumns,
]);

/**
 * A task of the state with its project, its parley and its merge summary. The frame carries more keys, such as the
 * summary of the run, which the page does not read.
 */
export type StateTask = Static<typeof StateTask>;

const Frame = Type.Object({
	projects: Type.Array(Type.String()),
	tasks: Type.Array(StateTask),
	settings: Type.Record(Type.String(), Settings),
});

export type PageState = Static<typeof Frame>;

/** The state in the frame `data`, or `null` when it is not JSON or the schema refuses it. */
export function parseState(data: string): PageState | null {
	let frame: unknown;

	try {
		frame = JSON.parse(data);
	} catch {
		return null;
	}

	return Value.Check(Frame, frame) ? frame : null;
}
