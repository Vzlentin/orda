/**
 * The keys of the page: `b`, `x` and `r` move the selected task, except while the focus is in a field. A key press
 * comes as plain data, so the guard needs no DOM.
 */
import type { Stage } from "../../src/store/schema.ts";
import type { StateTask } from "./state.ts";
import { detailMode } from "./tasks.ts";

/** A key press: its key, its modifiers, whether a handler took it, and whether the focus is in a field. */
export type KeyPress = {
	key: string;
	metaKey: boolean;
	ctrlKey: boolean;
	altKey: boolean;
	defaultPrevented: boolean;
	inField: boolean;
};

/**
 * The stage that `press` moves `task` to, or `null` when the key does nothing: `b` parks an inbox task, `x` marks a
 * todo done, and `r` moves a task that is not in ready or done to ready.
 */
export function keyStage(press: KeyPress, task: StateTask | undefined): Stage | null {
	if (task === undefined || press.inField || press.defaultPrevented) return null;

	if (press.metaKey || press.ctrlKey || press.altKey) return null;

	if (press.key === "b" && task.stage === "inbox") return "backlog";

	if (press.key === "x" && detailMode(task) === "todo" && task.stage !== "done") return "done";

	if (press.key === "r" && task.stage !== "ready" && task.stage !== "done") return "ready";

	return null;
}
