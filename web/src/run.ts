/**
 * What the run pane shows of a run: the frames of `GET /api/runs/<id>/stream`, checked as they arrive, the actions of
 * the run, the bodies of its resume, and the conversation of a line.
 */
import { type Static, Type } from "typebox";
import { Value } from "typebox/value";
import { nullable } from "../../src/store/schema.ts";

const RunLine = Type.Object({ text: Type.String(), conversation: nullable(Type.Integer()) });

/**
 * A frame of the run stream: the parts of the run view that the page reads. The run status is a string, as the page
 * compares it only with `waiting`. The frame carries more keys, which the page does not read.
 */
const RunFrame = Type.Object({
	runId: Type.String(),
	workflow: Type.String(),
	runStatus: Type.String(),
	ended: Type.Boolean(),
	resumable: Type.Boolean(),
	question: nullable(Type.String()),
	end: Type.Union([
		Type.Object({ report: Type.Array(Type.String()) }),
		Type.Object({ error: Type.String() }),
		Type.Null(),
	]),
	lines: Type.Array(RunLine),
});

export type RunFrame = Static<typeof RunFrame>;

export type RunLine = Static<typeof RunLine>;

/** The view in the frame `data`, or `null` when it is not JSON or the schema refuses it. */
export function parseRunView(data: string): RunFrame | null {
	let frame: unknown;

	try {
		frame = JSON.parse(data);
	} catch {
		return null;
	}

	return Value.Check(RunFrame, frame) ? frame : null;
}

/** The action of the run pane: Stop, the answer box with the question, Resume, or nothing. */
export type RunAction =
	| { kind: "stop" }
	| { kind: "answer"; question: string | null }
	| { kind: "resume" }
	| { kind: "none" };

/** The action of `view`: Stop while it runs, else the answer box while it waits, else Resume when it can go on. */
export function runActions(view: RunFrame): RunAction {
	if (!view.ended) return { kind: "stop" };

	if (view.runStatus === "waiting") return { kind: "answer", question: view.question };

	return view.resumable ? { kind: "resume" } : { kind: "none" };
}

/** The body of `POST /api/tasks/<project>/<id>/merge` and of `POST /api/runs/<id>/stop`. */
export type EmptyBody = Record<string, never>;

/** The body of `POST /api/runs/<id>/resume`. */
export type ResumeBody = { answer: string } | EmptyBody;

/** The body of the resume of the answer box with the answer `text`, or `null` for an answer that is blank. */
export function answerResumeBody(text: string): { answer: string } | null {
	return text.trim() === "" ? null : { answer: text };
}

/** The conversation of a run line in the project `project`, as the inspect view takes it. */
export type ConversationTarget = { project: string; conversation: string };

/** The conversation of `line`, or `null` when the line has no agent. */
export function conversationTarget(project: string, line: RunLine): ConversationTarget | null {
	return line.conversation === null ? null : { project, conversation: String(line.conversation) };
}

/** The path of the run route of `runId`. */
export function runPath(runId: string): string {
	return `/api/runs/${runId}`;
}
