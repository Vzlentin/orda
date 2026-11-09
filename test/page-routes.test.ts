import { describe, expect, test, vi } from "vite-plus/test";
import { writeParley } from "../src/parley/files.ts";
import type { RunView } from "../src/store/workflows.ts";
import { autoDrainBody, queueBody } from "../web/src/filter.ts";
import { answerBody, answerPath, decisionCards } from "../web/src/parley.ts";
import { answerResumeBody, conversationTarget, parseRunView, runActions, runPath } from "../web/src/run.ts";
import { parseState, type StateTask } from "../web/src/state.ts";
import {
	captureBody,
	checkboxStage,
	keepDraft,
	moves,
	saveBody,
	shipQueueBody,
	detailMode,
	stageBody,
	type TaskPatchBody,
} from "../web/src/tasks.ts";
import { add, addReady, agent, base, call, fake, openStream, toMerge, useServer } from "./server-helpers.ts";
import { commit, listed, parleyOf, repositoryOf } from "./store/helpers.ts";

useServer();

/** The tasks of `project` as the state gives them to the page. */
async function stateTasks(project: string): Promise<StateTask[]> {
	const state = parseState(JSON.stringify((await call("GET", `/api/state?project=${project}`)).json));

	if (state === null) throw new Error("the page cannot read the state");

	return state.tasks;
}

describe("the bodies of the page", () => {
	/** The task `id` of `orda` as the state gives it to the page. */
	async function stateTask(id: string): Promise<StateTask> {
		const found = (await stateTasks("orda")).find((task) => task.id === id);

		if (found === undefined) throw new Error(`no task ${id} in the state`);

		return found;
	}

	function patch(task: StateTask, body: TaskPatchBody) {
		return call("PATCH", `/api/tasks/${task.project}/${task.id}`, JSON.stringify(body));
	}

	test("a capture adds a trimmed todo to the inbox of its project", async () => {
		const { status, json } = await call(
			"POST",
			"/api/tasks",
			JSON.stringify(captureBody("orda", "  Fix the tab bar ")),
		);

		expect({ status, title: json.title, stage: json.stage, reason: json.reason, origin: json.origin }).toEqual({
			status: 201,
			title: "Fix the tab bar",
			stage: "inbox",
			reason: "todo",
			origin: "user",
		});
	});

	test("each move of a todo, and its checkbox, go to their stage", async () => {
		const id = await add("Fix the tab bar");
		const stages: string[] = [];

		for (const label of ["Park", "To inbox", "Ready", "Done"]) {
			const task = await stateTask(id);
			const move = moves(task).find((shown) => shown.label === label);

			if (move === undefined) throw new Error(`no ${label} for a task in ${task.stage}`);

			stages.push((await patch(task, { stage: move.stage })).json.stage);
		}

		const done = await stateTask(id);

		stages.push((await patch(done, { stage: checkboxStage(done) })).json.stage);

		expect(stages).toEqual(["backlog", "inbox", "ready", "done", "inbox"]);
	});

	test("a save of the draft writes the body", async () => {
		const task = await stateTask(await add("Fix the tab bar"));
		const draft = keepDraft(null, task);

		draft.text = "The tabs overlap.";

		const body = saveBody(draft, task);

		if (body === null) throw new Error("the draft saves nothing");

		expect((await patch(task, body)).json.body).toBe("The tabs overlap.");
		expect(saveBody(draft, await stateTask(task.id))).toBeNull();
	});

	test.each([
		["off", false, "ready"],
		["on", true, "running"],
	])("Ship now with Auto-drain %s saves the draft and starts one run", async (_, on, stage) => {
		expect((await call("PATCH", "/api/settings", JSON.stringify(autoDrainBody("orda", on)))).status).toBe(200);

		const task = await stateTask(await add("Fix the tab bar"));
		const draft = keepDraft(null, task);

		draft.text = "The tabs overlap.";

		const moved = await patch(task, stageBody("ready", task, draft));

		expect({ stage: moved.json.stage, body: moved.json.body }).toEqual({ stage, body: "The tabs overlap." });

		const body = shipQueueBody(moved.json, task.project);

		if (body !== null) {
			expect(await call("POST", "/api/queue/run", JSON.stringify(body))).toEqual({
				status: 200,
				json: { started: [{ project: "orda", taskId: task.id, runId: "started-1" }] },
			});
		}

		expect(fake.starts).toEqual([{ project: "orda", item: "Fix the tab bar\n\nThe tabs overlap." }]);

		const shipped = await stateTask(task.id);

		expect({ runId: shipped.runId, body: shipped.body }).toEqual({ runId: "started-1", body: "The tabs overlap." });
	});

	test.each([
		["all", ["main", "orda"]],
		["orda", ["orda"]],
	])("Run ready queue and Auto-drain of %s cover %j", async (filter, projects) => {
		await addReady("Fix the tab bar");
		await addReady("Fix the docs", "main");

		const { json } = await call("POST", "/api/queue/run", JSON.stringify(queueBody(filter)));

		expect(json.started.map((started: { project: string }) => started.project)).toEqual(projects);
		expect(
			Object.keys((await call("PATCH", "/api/settings", JSON.stringify(autoDrainBody(filter, true)))).json.settings),
		).toEqual(projects);
	});
});

describe("the detail pane of the page", () => {
	const RUN_ID = "20261109T003123-8118c46d";

	/** A ship run that waits for an answer, with the conversations 12 and 15 on its steps. */
	const WAITING: RunView = {
		runId: RUN_ID,
		project: "orda",
		workflow: "ship",
		title: "Fix the tab bar",
		status: "waiting",
		runStatus: "waiting",
		ended: true,
		resumable: true,
		question: "Which tab goes first?",
		end: null,
		lines: [
			{ text: `run ${RUN_ID} ship waiting Fix the tab bar`, conversation: null },
			{ text: "✓ research", conversation: 12 },
			{ text: "… plan", conversation: 15 },
		],
	};

	test("the server gives the page", async () => {
		expect((await fetch(new URL("/", base))).status).toBe(200);
	});

	test("an option of a card answers the parley, tells the agent, and shows on in the next state", async () => {
		writeParley(parleyOf("orda-mobile"));

		const [parley] = (await stateTasks("main")).filter((task) => task.parleySlug === "orda-mobile");

		if (parley?.parley == null) throw new Error("no parley task with its parley in main");

		expect(detailMode(parley)).toBe("parley");

		const [card] = decisionCards(parley.parley);
		const option = card?.options.find((shown) => shown.key === "b");

		if (card === undefined || option === undefined) throw new Error("no option b on the first card");

		expect(option.on).toBe(false);

		const reply = await call("POST", answerPath("orda-mobile"), JSON.stringify(answerBody(card.n, option.key)));

		expect(reply.status).toBe(200);
		expect(agent.sent).toEqual([{ project: "main", message: "[orda-mobile] 1b" }]);

		const [answered] = (await stateTasks("main")).filter((task) => task.parleySlug === "orda-mobile");

		if (answered?.parley == null) throw new Error("the parley task is gone");

		expect(decisionCards(answered.parley)[0]?.options.map((shown) => [shown.key, shown.on])).toEqual([
			["a", false],
			["b", true],
		]);
	});

	test("Merge of a to-merge task gives it in done", async () => {
		const id = await toMerge(repositoryOf());
		const [task] = await stateTasks("orda");

		if (task === undefined) throw new Error("no to-merge task");

		expect({ mode: detailMode(task), branch: task.branch, base: task.merge?.base }).toEqual({
			mode: "merge",
			branch: "ship/tab-bar",
			base: "main",
		});
		expect(task.merge?.diffStat).toContain("1 file changed");

		const { status, json } = await call("POST", `/api/tasks/${task.project}/${id}/merge`, JSON.stringify({}));

		expect({ status, stage: json.stage }).toEqual({ status: 200, stage: "done" });
	});

	test("Merge of a branch that is not a fast-forward gets 409 with an error", async () => {
		const repository = repositoryOf();

		commit(repository, "other.md");

		const id = await toMerge(repository);
		const { status, json } = await call("POST", `/api/tasks/orda/${id}/merge`, JSON.stringify({}));

		expect({ status, json }).toEqual({
			status: 409,
			json: { error: "git merge --ff-only ship/tab-bar: fatal: Not possible to fast-forward, aborting." },
		});
	});

	test("the run stream gives the action of each view, and the action reaches the run", async () => {
		fake.runs.set("orda", [{ ...listed(RUN_ID, "waiting"), title: "Fix the tab bar" }]);
		fake.views.set(RUN_ID, WAITING);

		const [task] = await stateTasks("orda");

		if (task?.runId == null) throw new Error("no run task");

		expect(detailMode(task)).toBe("run");

		const path = runPath(task.runId);
		const stream = await openStream<unknown>(`${path}/stream`);

		/** The view of the frame `n` of the stream, as the page reads it. */
		async function frame(n: number) {
			await vi.waitFor(() => expect(stream.frames.length).toBeGreaterThan(n), { timeout: 3_000 });

			const view = parseRunView(JSON.stringify(stream.frames[n]));

			if (view === null) throw new Error(`the page cannot read frame ${n}`);

			return view;
		}

		try {
			const waiting = await frame(0);

			expect(runActions(waiting)).toEqual({ kind: "answer", question: "Which tab goes first?" });
			expect(waiting.lines.flatMap((line) => conversationTarget(task.project, line) ?? [])).toEqual([
				{ project: "orda", conversation: "12" },
				{ project: "orda", conversation: "15" },
			]);
			expect((await call("POST", `${path}/resume`, JSON.stringify(answerResumeBody("the inbox")))).status).toBe(200);

			fake.views.set(RUN_ID, { ...WAITING, status: "running", runStatus: "running", ended: false, question: null });

			expect(runActions(await frame(1))).toEqual({ kind: "stop" });
			expect((await call("POST", `${path}/stop`, JSON.stringify({}))).status).toBe(200);

			fake.views.set(RUN_ID, {
				...WAITING,
				status: "failed",
				runStatus: "failed",
				question: null,
				end: { error: "the plan step failed" },
			});

			expect(runActions(await frame(2))).toEqual({ kind: "resume" });
			expect((await call("POST", `${path}/resume`, JSON.stringify({}))).status).toBe(200);
		} finally {
			stream.close();
		}

		expect(fake.stops).toEqual([RUN_ID]);
		expect(fake.resumes).toStrictEqual([
			{ runId: RUN_ID, answer: "the inbox" },
			{ runId: RUN_ID, answer: undefined },
		]);
	});
});
