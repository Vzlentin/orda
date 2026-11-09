/**
 * The Orda routes: the state and its stream, the tasks and their merge, the parley answers, the queue run, the settings,
 * and the runs with their stream, their stop and their resume. A TypeBox schema checks each body at its route, and each
 * write goes through a store operation, `answerParley` or the workflows port.
 */
import type { IncomingMessage, ServerResponse } from "node:http";
import { Type } from "typebox";
import { Answer, answerLine, answerParley } from "../parley/answers.ts";
import { allProjects, errorLine, withStore } from "../store/database.ts";
import { DrainIds, drain, drainAll } from "../store/drain.ts";
import { merge } from "../store/merge.ts";
import { parleyOwner } from "../store/parleys.ts";
import { Stage } from "../store/schema.ts";
import { type Settings, SettingsChange, setSettings } from "../store/settings.ts";
import { readState } from "../store/state.ts";
import { createTask, editTask, moveTask, NewTask, TaskChange } from "../store/tasks.ts";
import type { WorkflowsPort } from "../store/workflows.ts";
import type { AgentSender } from "./agent.ts";
import { HttpError, readJson, sendJson } from "./http.ts";
import { streamReads } from "./stream.ts";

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

/** The body of `POST /api/parleys/<slug>/answer`: one answer or more. */
const AnswerInput = Type.Object({ answers: Type.Array(Answer, { minItems: 1 }) }, { additionalProperties: false });

/** The body of `POST /api/queue/run`. Without `project`, the run drains every project, and `taskIds` is refused. */
const QueueInput = Type.Object(
	{ project: Type.Optional(Type.String()), taskIds: Type.Optional(DrainIds.properties.taskIds) },
	{ additionalProperties: false },
);

/** The body of `POST /api/tasks/<project>/<id>/merge` and of `POST /api/runs/<id>/stop`: `{}`. */
const EmptyInput = Type.Object({}, { additionalProperties: false });

/** The body of `POST /api/runs/<id>/resume`: the answer of a run that waits for one, if any. */
const ResumeInput = Type.Object({ answer: Type.Optional(Type.String()) }, { additionalProperties: false });

/** A run ID: letters, digits, `_` and `-`, as in the name of a run directory, so that it is never a path. */
const RUN_ID = /^[\w-]+$/;

/** The services behind the routes. Tests pass fakes. */
export type Ports = {
	/** The workflows port of the state reads, the drains, the merge and the run routes. */
	readonly workflows: WorkflowsPort;
	/** The sender of the answer lines of the parleys to the project agent. */
	readonly agent: AgentSender;
};

/** A request to an Orda route, with its parsed URL, the segments that the groups of its path match, and the ports. */
type RouteRequest = {
	readonly req: IncomingMessage;
	readonly res: ServerResponse;
	readonly url: URL;
	readonly segments: readonly string[];
	readonly ports: Ports;
};

/** An Orda route: its method, its path, and the handler that replies. */
type Route = readonly [method: string, path: RegExp, serve: (request: RouteRequest) => Promise<void>];

/**
 * The Orda routes, in the order of the spec. The segments of a path are not decoded: a project name, a task ID, a slug
 * and a run ID need no encoding.
 */
const ROUTES: readonly Route[] = [
	["GET", /^\/api\/state$/, getState],
	["GET", /^\/api\/state\/stream$/, getStateStream],
	["POST", /^\/api\/tasks$/, addTask],
	["PATCH", /^\/api\/tasks\/([^/]+)\/([^/]+)$/, changeTask],
	["POST", /^\/api\/tasks\/([^/]+)\/([^/]+)\/merge$/, mergeTask],
	["POST", /^\/api\/parleys\/([^/]+)\/answer$/, answer],
	["POST", /^\/api\/queue\/run$/, runQueue],
	["PATCH", /^\/api\/settings$/, changeSettings],
	["GET", /^\/api\/runs\/([^/]+)$/, getRun],
	["GET", /^\/api\/runs\/([^/]+)\/stream$/, getRunStream],
	["POST", /^\/api\/runs\/([^/]+)\/stop$/, stopRun],
	["POST", /^\/api\/runs\/([^/]+)\/resume$/, resumeRun],
];

/** Serves `req` when it is an Orda route, and tells whether it was one. `url` is its parsed URL. */
export async function routeRequest(
	req: IncomingMessage,
	res: ServerResponse,
	url: URL,
	ports: Ports,
): Promise<boolean> {
	for (const [method, path, serve] of ROUTES) {
		const match = req.method === method ? path.exec(url.pathname) : null;

		if (match !== null) {
			await serve({ req, res, url, segments: match.slice(1), ports });

			return true;
		}
	}

	return false;
}

/** The `project` query of `url`, if any. */
function projectQuery(url: URL): string | undefined {
	return url.searchParams.get("project") ?? undefined;
}

/** The run ID of the path segment `segment`. A segment that is not a run ID gets 400. */
function runIdOf(segment: string): string {
	if (!RUN_ID.test(segment)) {
		throw new HttpError(400, `${JSON.stringify(segment)}: expected a run ID (letters, digits, _ and -)`);
	}

	return segment;
}

/** Replies the state of the project of the query, or of every project. */
async function getState({ res, url, ports }: RouteRequest): Promise<void> {
	sendJson(res, 200, await readState(ports.workflows, projectQuery(url)));
}

/** Streams the state of the project of the query, or of every project. */
async function getStateStream({ res, url, ports }: RouteRequest): Promise<void> {
	await streamReads(res, () => readState(ports.workflows, projectQuery(url)));
}

/** Creates a todo task of the inbox by the user, from the body, and replies it with 201. */
async function addTask({ req, res }: RouteRequest): Promise<void> {
	const { project, title, body } = await readJson(req, TaskInput);

	const task = await withStore(project, (store) =>
		createTask(store, { title, body: body ?? "", origin: "user", place: { stage: "inbox", reason: "todo" } }),
	);

	sendJson(res, 201, task);
}

/**
 * Edits the title and the body of the task of the path, then moves it to the stage of the body with the store move,
 * which starts its run with auto-drain. So the run gets the new title and body.
 */
async function changeTask({ req, res, segments: [project = "", id = ""], ports }: RouteRequest): Promise<void> {
	const { stage, ...change } = await readJson(req, TaskEdit);

	const task = await withStore(project, async (store) => {
		const edited = editTask(store, id, change);

		return stage === undefined ? edited : moveTask(store, id, stage, ports.workflows);
	});

	sendJson(res, 200, task);
}

/** Merges the branch of the task of the path into its base branch, and replies the task. The body must be `{}`. */
async function mergeTask({ req, res, segments: [project = "", id = ""], ports }: RouteRequest): Promise<void> {
	await readJson(req, EmptyInput);
	sendJson(res, 200, await merge(project, id, ports.workflows));
}

/**
 * Applies the answers of the body to the parley of the path, sends their answer line to the project agent of its
 * owner project, and replies the parley. The owner is known before the write, so a failed lookup writes nothing. A
 * send that fails gives 502, and the file keeps the answers.
 */
async function answer({ req, res, segments: [slug = ""], ports }: RouteRequest): Promise<void> {
	const { answers } = await readJson(req, AnswerInput);
	const owner = await parleyOwner(slug);
	const parley = answerParley(slug, answers);

	try {
		await ports.agent.send(owner, answerLine(slug, answers));
	} catch (cause) {
		throw new HttpError(502, errorLine(cause));
	}

	sendJson(res, 200, parley);
}

/**
 * Drains the project of the body, its `taskIds` or all its ready tasks, or every project with no project, and replies
 * the started runs.
 */
async function runQueue({ req, res, ports }: RouteRequest): Promise<void> {
	const { project, taskIds } = await readJson(req, QueueInput);

	if (project === undefined && taskIds !== undefined) {
		throw new HttpError(400, "taskIds: expected only with a project");
	}

	const started =
		project === undefined ? await drainAll(ports.workflows) : await drain(project, ports.workflows, taskIds);

	sendJson(res, 200, { started });
}

/** Sets the settings of the body on its project, or on every project, and replies them, keyed by project. */
async function changeSettings({ req, res }: RouteRequest): Promise<void> {
	const { project, ...change } = await readJson(req, SettingsEdit);
	const settings: Record<string, Settings> = {};

	for (const name of project === undefined ? allProjects() : [project]) {
		settings[name] = await withStore(name, (store) => setSettings(store, change));
	}

	sendJson(res, 200, { settings });
}

/** Replies the view of the run of the path. */
async function getRun({ res, segments: [id = ""], ports }: RouteRequest): Promise<void> {
	sendJson(res, 200, await ports.workflows.runView(runIdOf(id)));
}

/** Streams the view of the run of the path. */
async function getRunStream({ res, segments: [id = ""], ports }: RouteRequest): Promise<void> {
	const runId = runIdOf(id);

	await streamReads(res, () => ports.workflows.runView(runId));
}

/** Stops the run of the path, and replies its run ID. The body must be `{}`. */
async function stopRun({ req, res, segments: [id = ""], ports }: RouteRequest): Promise<void> {
	await readJson(req, EmptyInput);

	const runId = runIdOf(id);

	await ports.workflows.stopRun(runId);
	sendJson(res, 200, { runId });
}

/** Resumes the run of the path in the background, with the answer of the body if any, and replies its run ID. */
async function resumeRun({ req, res, segments: [id = ""], ports }: RouteRequest): Promise<void> {
	const { answer } = await readJson(req, ResumeInput);
	const runId = runIdOf(id);

	await ports.workflows.resumeRun(runId, answer);
	sendJson(res, 200, { runId });
}
