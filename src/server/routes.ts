/**
 * The Orda routes: the state and its stream, the tasks and the settings. A TypeBox schema checks each body at its route,
 * and each write goes through a store operation.
 */
import type { IncomingMessage, ServerResponse } from "node:http";
import { Type } from "typebox";
import { allProjects, withStore } from "../store/database.ts";
import { Stage } from "../store/schema.ts";
import { type Settings, SettingsChange, setSettings } from "../store/settings.ts";
import { readState } from "../store/state.ts";
import { createTask, editTask, moveTask, NewTask, TaskChange } from "../store/tasks.ts";
import type { WorkflowsPort } from "../store/workflows.ts";
import { readJson, sendJson } from "./http.ts";
import { streamState } from "./stream.ts";

/** The body of `POST /api/tasks`. */
const TaskInput = Type.Object(
	{ project: Type.String(), title: NewTask.properties.title, body: NewTask.properties.body },
	{ additionalProperties: false },
);

/** The body of `PATCH /api/tasks/<project>/<id>`. */
const TaskEdit = Type.Object(
	{ ...TaskChange.properties, stage: Type.Optional(Stage) },
	{ additionalProperties: false },
);

/** The body of `PATCH /api/settings`. Without `project`, the change goes to every project. */
const SettingsEdit = Type.Object(
	{ project: Type.Optional(Type.String()), ...SettingsChange.properties },
	{ additionalProperties: false },
);

/** The path of one task. The segments are not decoded: a project name and a task ID need no encoding. */
const TASK_PATH = /^\/api\/tasks\/([^/]+)\/([^/]+)$/;

/** Serves `req` when it is an Orda route, and tells whether it was one. `url` is its parsed URL. */
export async function routeRequest(
	req: IncomingMessage,
	res: ServerResponse,
	url: URL,
	workflows: WorkflowsPort,
): Promise<boolean> {
	const project = url.searchParams.get("project") ?? undefined;

	switch (`${req.method} ${url.pathname}`) {
		case "GET /api/state":
			sendJson(res, 200, await readState(workflows, project));

			return true;
		case "GET /api/state/stream":
			await streamState(res, workflows, project);

			return true;
		case "POST /api/tasks":
			sendJson(res, 201, await addTask(req));

			return true;
		case "PATCH /api/settings":
			sendJson(res, 200, { settings: await changeSettings(req) });

			return true;
	}

	const task = TASK_PATH.exec(url.pathname);

	if (req.method !== "PATCH" || task === null) return false;

	const [, taskProject = "", id = ""] = task;

	sendJson(res, 200, await changeTask(req, taskProject, id, workflows));

	return true;
}

/** Creates a todo task of the inbox by the user, from the body of `req`. */
async function addTask(req: IncomingMessage) {
	const { project, title, body } = await readJson(req, TaskInput);

	return withStore(project, (store) =>
		createTask(store, { title, body: body ?? "", origin: "user", place: { stage: "inbox", reason: "todo" } }),
	);
}

/**
 * Edits the title and the body of the task `id` of `project`, then moves it to the stage of the body with the store
 * move, which starts its run with auto-drain. So the run gets the new title and body.
 */
async function changeTask(req: IncomingMessage, project: string, id: string, workflows: WorkflowsPort) {
	const { stage, ...change } = await readJson(req, TaskEdit);

	return withStore(project, async (store) => {
		const task = editTask(store, id, change);

		return stage === undefined ? task : moveTask(store, id, stage, workflows);
	});
}

/** Sets the settings of the body of `req` on its project, or on every project, and gives them, keyed by project. */
async function changeSettings(req: IncomingMessage): Promise<Record<string, Settings>> {
	const { project, ...change } = await readJson(req, SettingsEdit);
	const settings: Record<string, Settings> = {};

	for (const name of project === undefined ? allProjects() : [project]) {
		settings[name] = await withStore(name, (store) => setSettings(store, change));
	}

	return settings;
}
