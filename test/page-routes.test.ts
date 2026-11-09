import { describe, expect, test } from "vite-plus/test";
import { autoDrainBody, queueBody } from "../web/src/filter.ts";
import { parseState, type StateTask } from "../web/src/state.ts";
import {
	captureBody,
	checkboxStage,
	keepDraft,
	moves,
	saveBody,
	shipQueueBody,
	stageBody,
	type TaskPatchBody,
} from "../web/src/tasks.ts";
import { add, addReady, call, fake, useServer } from "./server-helpers.ts";

useServer();

describe("the bodies of the page", () => {
	/** The task `id` of `orda` as the state gives it to the page. */
	async function stateTask(id: string): Promise<StateTask> {
		const state = parseState(JSON.stringify((await call("GET", "/api/state?project=orda")).json));
		const found = state?.tasks.find((task) => task.id === id);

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
