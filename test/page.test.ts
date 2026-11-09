import { describe, expect, test } from "vite-plus/test";
import type { Parley } from "../src/parley/check.ts";
import type { PlaceColumns, Settings, Stage } from "../src/store/schema.ts";
import { agentTarget, autoDrainBody, autoDrainOn, inStage, queueBody } from "../web/src/filter.ts";
import { type KeyPress, keyStage } from "../web/src/keys.ts";
import { answerBody, answerPath, decisionCards } from "../web/src/parley.ts";
import {
	answerResumeBody,
	conversationTarget,
	parseRunView,
	type RunAction,
	type RunFrame,
	runActions,
	runPath,
} from "../web/src/run.ts";
import { sync } from "../web/src/slot.ts";
import { type PageState, parseState, type StateTask } from "../web/src/state.ts";
import {
	ageText,
	badge,
	canShip,
	captureBody,
	checkboxStage,
	decayDays,
	detailMode,
	hasCheckbox,
	keepDraft,
	moves,
	parkedNote,
	saveBody,
	shipQueueBody,
	stageBody,
} from "../web/src/tasks.ts";

const DAY = 86_400_000;

const INBOX: PlaceColumns = { stage: "inbox", reason: "todo", parked: null };

const PARLEY: PlaceColumns = { stage: "inbox", reason: "parley", parked: null };

const READY: PlaceColumns = { stage: "ready", reason: null, parked: null };

const RUNNING: PlaceColumns = { stage: "running", reason: null, parked: null };

const DONE: PlaceColumns = { stage: "done", reason: null, parked: null };

/** A todo of `project` in the inbox, with `fields` over it. */
function task(fields: Partial<StateTask> = {}, place: PlaceColumns = INBOX): StateTask {
	return {
		id: "t1",
		title: "Fix the tab bar",
		body: "",
		origin: "user",
		parleySlug: null,
		runId: null,
		runStatus: null,
		branch: null,
		head: null,
		createdAt: 0,
		updatedAt: 0,
		project: "orda",
		parley: null,
		merge: null,
		...fields,
		...place,
	};
}

const SETTINGS = {
	main: { autoDrain: true, inboxDecayDays: 5 },
	orda: { autoDrain: false, inboxDecayDays: 3 },
} satisfies Record<string, Settings>;

const STATE: PageState = {
	projects: ["main", "orda"],
	tasks: [
		task({ id: "a", project: "main" }),
		task({ id: "b" }),
		task({ id: "c" }, { stage: "ready", reason: null, parked: null }),
		task({ id: "d", project: "main" }, { stage: "ready", reason: null, parked: null }),
	],
	settings: SETTINGS,
};

/** An open parley: decision 1 has a tension and the answer `b`, decision 2 an own answer, and decision 3 no answer. */
const MOBILE: Parley = {
	slug: "orda-mobile",
	status: "open",
	title: "The orda-mobile parley",
	goal: "Decide the phone layout.",
	decisions: [
		{
			n: 1,
			title: "First tab",
			kind: "your call",
			tension: "the inbox or the agent",
			options: [
				{ key: "a", label: "the inbox" },
				{ key: "b", label: "the agent" },
			],
			plan: "a",
			answer: "b",
		},
		{
			n: 2,
			title: "Park gesture",
			kind: "my call",
			options: [{ key: "a", label: "a swipe" }],
			plan: "a",
			answer: "own",
			label: "a long press",
		},
		{ n: 3, title: "Inbox order", kind: "your call", options: [{ key: "a", label: "newest first" }], plan: "a" },
	],
};

describe("the state frames", () => {
	const frame = {
		projects: ["orda"],
		tasks: [{ ...task(), parley: null, run: null, merge: null }],
		settings: SETTINGS,
	};

	test.each<[string, string, boolean]>([
		["a state with the extra keys of the server", JSON.stringify(frame), true],
		["a project with no settings", JSON.stringify({ ...frame, settings: {} }), true],
		["text that is not JSON", "{", false],
		[
			"settings with an unknown key",
			JSON.stringify({ ...frame, settings: { orda: { ...SETTINGS.orda, x: 1 } } }),
			false,
		],
		["settings with no autoDrain", JSON.stringify({ ...frame, settings: { orda: { inboxDecayDays: 3 } } }), false],
		["an inbox task with no reason", JSON.stringify({ ...frame, tasks: [{ ...task(), reason: null }] }), false],
		[
			"a parley task with its parley",
			JSON.stringify({ ...frame, tasks: [{ ...task({ parley: MOBILE }, PARLEY), run: null }] }),
			true,
		],
		[
			"a parley that is not a parley file",
			JSON.stringify({ ...frame, tasks: [{ ...task({}, PARLEY), parley: { ...MOBILE, status: "closed" } }] }),
			false,
		],
		[
			"a to-merge task with its merge summary",
			JSON.stringify({ ...frame, tasks: [{ ...task({ merge: { base: "main", diffStat: null } }), run: null }] }),
			true,
		],
		["a merge summary with no base", JSON.stringify({ ...frame, tasks: [{ ...task(), merge: {} }] }), false],
		["a task with no merge key", JSON.stringify({ ...frame, tasks: [{ ...task(), merge: undefined }] }), false],
	])("%s is %s", (_, data, read) => {
		expect(parseState(data) !== null).toBe(read);
	});
});

describe("the filter", () => {
	test.each<[string, Stage, string[]]>([
		["all", "inbox", ["a", "b"]],
		["orda", "inbox", ["b"]],
		["main", "ready", ["d"]],
		["orda", "done", []],
	])("%s in %s gives %j", (filter, stage, ids) => {
		expect(inStage(STATE.tasks, stage, filter).map((found) => found.id)).toEqual(ids);
	});

	test.each<[string, StateTask | undefined, string]>([
		["orda", task({ project: "main" }), "orda"],
		["all", task({ project: "orda" }), "orda"],
		["all", undefined, "main"],
	])("the agent of %s with the selected task %j is %s", (filter, selected, target) => {
		expect(agentTarget(filter, selected)).toBe(target);
	});

	test.each<[string, PageState, boolean]>([
		["main", STATE, true],
		["orda", STATE, false],
		["all", STATE, false],
		["all", { ...STATE, settings: { main: SETTINGS.main, orda: { autoDrain: true, inboxDecayDays: 3 } } }, true],
		["all", { ...STATE, settings: { main: SETTINGS.main } }, false],
	])("Auto-drain of %s", (filter, state, on) => {
		expect(autoDrainOn(state, filter)).toBe(on);
	});

	test.each([
		["all", true, { autoDrain: true }, {}],
		["orda", false, { project: "orda", autoDrain: false }, { project: "orda" }],
	])("the bodies of %s", (filter, on, settings, queue) => {
		expect(autoDrainBody(filter, on)).toEqual(settings);
		expect(queueBody(filter)).toEqual(queue);
	});
});

describe("the task rows", () => {
	test.each([
		[0, "today"],
		[DAY - 1, "today"],
		[DAY, "1d"],
		[9 * DAY + 5, "9d"],
		[-DAY, "today"],
	])("a task %i ms old is %s", (age, text) => {
		expect(ageText(1_000_000_000_000 - age, 1_000_000_000_000)).toBe(text);
	});

	test.each<[PlaceColumns, string]>([
		[INBOX, "todo"],
		[{ stage: "inbox", reason: "failed", parked: null }, "failed"],
		[{ stage: "running", reason: null, parked: null }, "running"],
		[{ stage: "done", reason: null, parked: null }, "done"],
		[{ stage: "ready", reason: null, parked: null }, ""],
		[{ stage: "backlog", reason: null, parked: "move" }, ""],
	])("the badge of %j is %j", (place, text) => {
		expect(badge(task({}, place))).toBe(text);
	});

	test.each<[string, Record<string, Settings>, number]>([
		["orda", SETTINGS, 3],
		["all", SETTINGS, 5],
		["nope", SETTINGS, 5],
		["orda", {}, 7],
	])("the decay days of %s", (project, settings, days) => {
		expect(decayDays(settings, project)).toBe(days);
	});

	test.each<[string, PlaceColumns, string]>([
		["orda", { stage: "backlog", reason: null, parked: "move" }, "parked with b"],
		["orda", { stage: "backlog", reason: null, parked: "decay" }, "aged out of the inbox after 3 days"],
		["main", { stage: "backlog", reason: null, parked: "decay" }, "aged out of the inbox after 5 days"],
		["orda", INBOX, ""],
	])("the note of a task of %s in %j", (project, place, note) => {
		expect(parkedNote(task({ project }, place), SETTINGS)).toBe(note);
	});

	test.each<[Partial<StateTask>, PlaceColumns, boolean, Stage]>([
		[{}, INBOX, true, "done"],
		[{}, { stage: "done", reason: null, parked: null }, true, "inbox"],
		[{ parleySlug: "orda-mobile" }, PARLEY, false, "done"],
		[{ parleySlug: "orda-mobile" }, READY, true, "done"],
		[{ runId: "run-1" }, RUNNING, false, "done"],
		[{ runId: "run-1" }, DONE, false, "inbox"],
	])("the checkbox of %j in %j", (fields, place, shown, stage) => {
		const row = task(fields, place);

		expect([hasCheckbox(row), checkboxStage(row)]).toEqual([shown, stage]);
	});
});

describe("the detail pane", () => {
	const contract = { parleySlug: "orda-mobile" };
	const run = { runId: "run-1" };

	test.each<[string, Partial<StateTask>, PlaceColumns, string]>([
		["an inbox todo", {}, INBOX, "todo"],
		["a parley in the inbox", contract, PARLEY, "parley"],
		["a run that waits", { ...contract, ...run }, { stage: "inbox", reason: "waiting", parked: null }, "run"],
		["a run that failed", run, { stage: "inbox", reason: "failed", parked: null }, "run"],
		["a merge", { ...run, branch: "ship/x" }, { stage: "inbox", reason: "to-merge", parked: null }, "merge"],
		["a parked todo", {}, { stage: "backlog", reason: null, parked: "move" }, "todo"],
		["a decayed parley", contract, { stage: "backlog", reason: null, parked: "decay" }, "todo"],
		["a locked contract in ready", contract, READY, "todo"],
		["a running run", { ...contract, ...run }, RUNNING, "run"],
		["a done todo with a run", { ...run, head: "abc123" }, DONE, "todo"],
		["a done todo", {}, DONE, "todo"],
	])("%s is a %s", (_, fields, place, mode) => {
		expect(detailMode(task(fields, place))).toBe(mode);
	});

	test.each<[Partial<StateTask>, PlaceColumns, string[], boolean]>([
		[{}, INBOX, ["Done x", "Park b", "Ready r"], true],
		[{}, { stage: "backlog", reason: null, parked: "move" }, ["Done x", "To inbox", "Ready r"], true],
		[{}, READY, ["Done x"], true],
		[{}, DONE, [], false],
		[{ parleySlug: "orda-mobile" }, READY, ["Done x"], true],
		[{ runId: "run-1" }, DONE, [], false],
	])("the moves of %j in %j", (fields, place, shown, ship) => {
		const row = task(fields, place);

		expect(moves(row).map((move) => `${move.label}${move.key === null ? "" : ` ${move.key}`}`)).toEqual(shown);
		expect(canShip(row)).toBe(ship);
	});

	test.each<[string, string, object | null]>([
		["orda", "  Try Vite+  ", { project: "orda", title: "Try Vite+" }],
		["main", " \t", null],
	])("a capture into %s of %j", (project, title, body) => {
		expect(captureBody(project, title)).toEqual(body);
	});

	test.each<[Stage, object | null]>([
		["ready", { project: "orda", taskIds: ["t1"] }],
		["running", null],
	])("Ship now after a move reply in %s posts %j", (stage, body) => {
		expect(shipQueueBody({ id: "t1", stage }, "orda")).toEqual(body);
	});

	test("a draft keeps its text for its task, and loads the body of another task", () => {
		const first = task({ body: "saved" });
		const draft = keepDraft(null, first);

		expect(draft).toEqual({ taskId: "t1", text: "saved" });

		draft.text = "unsaved";

		expect(keepDraft(draft, task({ body: "saved by the stream" }))).toEqual({ taskId: "t1", text: "unsaved" });
		expect(keepDraft(draft, task({ id: "t2", body: "other" }))).toEqual({ taskId: "t2", text: "other" });
	});

	test.each<[string, Stage, StateTask, string, object]>([
		["Ready", "ready", task(), "t1", { body: "draft", stage: "ready" }],
		["Ready of a locked contract", "ready", task(contract, READY), "t1", { body: "draft", stage: "ready" }],
		["Ready with the draft of another task", "ready", task(), "t2", { stage: "ready" }],
		[
			"Ready of a failed run",
			"ready",
			task(run, { stage: "inbox", reason: "failed", parked: null }),
			"t1",
			{ stage: "ready" },
		],
		["Done", "done", task(), "t1", { stage: "done" }],
		["Park", "backlog", task(), "t1", { stage: "backlog" }],
	])("%s sends %j", (_, stage, row, taskId, body) => {
		expect(stageBody(stage, row, { taskId, text: "draft" })).toEqual(body);
	});

	test("a move with no draft sends only its stage", () => {
		expect(stageBody("ready", task(), null)).toEqual({ stage: "ready" });
	});

	test.each<[string, object | null]>([
		["saved", null],
		["new text", { body: "new text" }],
	])("a draft %j saves %j", (text, body) => {
		expect(saveBody({ taskId: "t1", text }, task({ body: "saved" }))).toEqual(body);
	});
});

describe("the keys", () => {
	const press: KeyPress = {
		key: "b",
		metaKey: false,
		ctrlKey: false,
		altKey: false,
		defaultPrevented: false,
		inField: false,
	};

	const parley = task({ parleySlug: "orda-mobile" }, PARLEY);
	const running = task({ runId: "run-1" }, RUNNING);
	const failed = task({ runId: "run-1" }, { stage: "inbox", reason: "failed", parked: null });

	test.each<[string, Partial<KeyPress>, StateTask | undefined, Stage | null]>([
		["b on an inbox todo", {}, task(), "backlog"],
		["x on an inbox todo", { key: "x" }, task(), "done"],
		["r on an inbox todo", { key: "r" }, task(), "ready"],
		["b on an inbox parley", {}, parley, "backlog"],
		["b on a failed run", {}, failed, "backlog"],
		["x on a parley", { key: "x" }, parley, null],
		["x on a running run", { key: "x" }, running, null],
		["x on a done todo", { key: "x" }, task({}, DONE), null],
		["x on a ready todo", { key: "x" }, task({}, READY), "done"],
		["r on a parley", { key: "r" }, parley, "ready"],
		["r on a failed run", { key: "r" }, failed, "ready"],
		["r on a running run", { key: "r" }, running, "ready"],
		["r on a backlog todo", { key: "r" }, task({}, { stage: "backlog", reason: null, parked: "move" }), "ready"],
		["r on a ready todo", { key: "r" }, task({}, READY), null],
		["r on a done todo", { key: "r" }, task({}, DONE), null],
		["b on a backlog todo", {}, task({}, { stage: "backlog", reason: null, parked: "move" }), null],
		["b in a field", { inField: true }, task(), null],
		["b with ctrl", { ctrlKey: true }, task(), null],
		["b with meta", { metaKey: true }, task(), null],
		["b with alt", { altKey: true }, task(), null],
		["b that a handler took", { defaultPrevented: true }, task(), null],
		["b with no selected task", {}, undefined, null],
		["another key", { key: "q" }, task(), null],
	])("%s", (_, change, selected, stage) => {
		expect(keyStage({ ...press, ...change }, selected)).toBe(stage);
	});
});

describe("the parley cards", () => {
	test("each decision gives a card with its plan, its answer, its own label and its tension", () => {
		expect(decisionCards(MOBILE)).toEqual([
			{
				n: 1,
				heading: "1 · First tab",
				tension: "the inbox or the agent",
				own: null,
				options: [
					{ key: "a", text: "a · the inbox", plan: true, on: false },
					{ key: "b", text: "b · the agent", plan: false, on: true },
				],
			},
			{
				n: 2,
				heading: "2 · Park gesture",
				tension: null,
				own: "a long press",
				options: [{ key: "a", text: "a · a swipe", plan: true, on: false }],
			},
			{
				n: 3,
				heading: "3 · Inbox order",
				tension: null,
				own: null,
				options: [{ key: "a", text: "a · newest first", plan: true, on: false }],
			},
		]);
	});

	test("an option answers its decision at the answer route of its slug", () => {
		expect(answerBody(3, "a")).toEqual({ answers: [{ n: 3, answer: "a" }] });
		expect(answerPath("orda-mobile")).toBe("/api/parleys/orda-mobile/answer");
	});
});

describe("the run pane", () => {
	const VIEW: RunFrame = {
		runId: "run-1",
		workflow: "ship",
		runStatus: "running",
		ended: false,
		resumable: false,
		question: null,
		end: null,
		lines: [
			{ text: "run run-1 ship running Fix the tab bar", conversation: null },
			{ text: "✓ research", conversation: 12 },
		],
	};

	test.each<[string, Partial<RunFrame>, RunAction]>([
		["a running run", {}, { kind: "stop" }],
		[
			"a waiting run that can resume",
			{ runStatus: "waiting", ended: true, resumable: true, question: "Which tab?" },
			{ kind: "answer", question: "Which tab?" },
		],
		["a waiting run with no question", { runStatus: "waiting", ended: true }, { kind: "answer", question: null }],
		[
			"a failed run that can resume",
			{ runStatus: "failed", ended: true, resumable: true, end: { error: "boom" } },
			{ kind: "resume" },
		],
		["a done run", { runStatus: "done", ended: true, end: { report: ["shipped"] } }, { kind: "none" }],
	])("%s gives %j", (_, change, action) => {
		expect(runActions({ ...VIEW, ...change })).toEqual(action);
	});

	test.each<[string, object | null]>([
		["the inbox", { answer: "the inbox" }],
		[" \t", null],
		["", null],
	])("an answer with the text %j sends %j", (text, body) => {
		expect(answerResumeBody(text)).toEqual(body);
	});

	test.each([
		[12, { project: "orda", conversation: "12" }],
		[null, null],
	])("a line with the conversation %j targets %j", (conversation, target) => {
		expect(conversationTarget("orda", { text: "✓ research", conversation })).toEqual(target);
	});

	test("the run route has the run ID", () => {
		expect(runPath("run-1")).toBe("/api/runs/run-1");
	});

	test.each<[string, string, boolean]>([
		["a view with the extra keys of the server", JSON.stringify({ ...VIEW, project: "orda", title: "x" }), true],
		["a view that ended with a report", JSON.stringify({ ...VIEW, end: { report: ["shipped"] } }), true],
		["text that is not JSON", "{", false],
		["a view with no lines", JSON.stringify({ ...VIEW, lines: undefined }), false],
		["a line with a text conversation", JSON.stringify({ ...VIEW, lines: [{ text: "x", conversation: "12" }] }), false],
		["an end with neither a report nor an error", JSON.stringify({ ...VIEW, end: {} }), false],
	])("%s is %s", (_, data, read) => {
		expect(parseRunView(data) !== null).toBe(read);
	});
});

describe("the keyed slots", () => {
	test("a slot keeps its resource for the same key, and closes it for a new key or for nothing", () => {
		const opened: string[] = [];
		const closed: string[] = [];

		const want = (key: string) => ({
			key,
			open: () => {
				opened.push(key);

				return `view of ${key}`;
			},
		});

		const close = (value: string) => {
			closed.push(value);
		};

		const first = sync(null, want("main"), close);

		expect(sync(first, want("main"), close)).toBe(first);

		const second = sync(first, want("orda"), close);

		expect(second).toEqual({ key: "orda", value: "view of orda" });
		expect(sync(second, null, close)).toBeNull();
		expect(opened).toEqual(["main", "orda"]);
		expect(closed).toEqual(["view of main", "view of orda"]);
	});
});
