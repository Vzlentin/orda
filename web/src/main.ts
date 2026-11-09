/**
 * The Orda page: the top bar with the project filter, the List or the Board of the tasks in their five stages with the
 * capture, the center pane with the project agent, the detail pane of the selected task, and the phone tabs. It
 * follows `GET /api/state/stream`, and draws again on each frame. Each list is keyed by ID, so a row updates in place.
 */
import { type InspectView, mountInspect } from "/assets/inspect.js";
import { html, render } from "lit";
import { repeat } from "lit/directives/repeat.js";
import { STAGES, type Stage } from "../../src/store/schema.ts";
import { send, taskOf } from "./api.ts";
import { ALL, agentTarget, autoDrainBody, autoDrainOn, inStage, queueBody } from "./filter.ts";
import { keyStage } from "./keys.ts";
import { type PageState, parseState, type StateTask } from "./state.ts";
import {
	ageText,
	badge,
	canShip,
	captureBody,
	checkboxStage,
	type Draft,
	decayDays,
	detailMode,
	hasCheckbox,
	keepDraft,
	moves,
	parkedNote,
	saveBody,
	shipQueueBody,
	stageBody,
	type TaskPatchBody,
} from "./tasks.ts";

type Tab = "tasks" | "chat" | "detail";

let state: PageState | null = null;
let filter = ALL;
let status = "connecting to the state stream";
let error = "";
let view: "list" | "board" = "list";
let tab: Tab = "tasks";
let selected: string | null = null;
let capture = "";
let captureProject = "main";

/** The draft of the last drawing, which the next drawing keeps while the same task is selected. */
let lastDraft: Draft | null = null;

let mounted: { target: string; view: InspectView } | null = null;

/** The container of the inspect view. The view owns its children, and the same node stays across renders. */
const chat = document.createElement("div");

chat.className = "om-chat";

/** The selected task and the draft of its body. */
type Selection = { task: StateTask; draft: Draft };

/** The module state that a drawing reads, with a state and the selection. */
type Drawing = { state: PageState; selection: Selection | undefined; now: number };

/** Sets the error line from `reply`, or clears it, and draws again. */
function report(reply: { ok: true } | { ok: false; error: string }): void {
	error = reply.ok ? "" : reply.error;
	draw();
}

function taskPath(task: StateTask): string {
	return `/api/tasks/${task.project}/${task.id}`;
}

async function move(task: StateTask, body: TaskPatchBody): Promise<void> {
	const path = taskPath(task);

	report(taskOf(await send("PATCH", path, body), path));
}

async function add(): Promise<void> {
	const body = captureBody(captureProject, capture);

	if (body === null) return;

	const reply = taskOf(await send("POST", "/api/tasks", body), "/api/tasks");

	report(reply);

	if (!reply.ok) return;

	capture = "";
	selected = reply.task.id;
	draw();
}

async function save(task: StateTask, draft: Draft): Promise<void> {
	const body = saveBody(draft, task);

	if (body === null) return;

	const path = taskPath(task);

	report(taskOf(await send("PATCH", path, body), path));
}

/** Moves `task` to ready with its draft, then starts its run unless Auto-drain started it with the move. */
async function ship(task: StateTask, draft: Draft): Promise<void> {
	const path = taskPath(task);
	const moved = taskOf(await send("PATCH", path, stageBody("ready", task, draft)), path);

	report(moved);

	if (!moved.ok) return;

	const body = shipQueueBody(moved.task, task.project);

	if (body !== null) report(await send("POST", "/api/queue/run", body));
}

async function setAutoDrain(on: boolean): Promise<void> {
	report(await send("PATCH", "/api/settings", autoDrainBody(filter, on)));
}

async function runQueue(): Promise<void> {
	report(await send("POST", "/api/queue/run", queueBody(filter)));
}

function select(task: StateTask): void {
	selected = task.id;
	tab = "detail";
	draw();
}

function filterButton(drawing: Drawing, project: string) {
	const choose = () => {
		filter = project;

		if (project !== ALL) captureProject = project;

		draw();
	};

	return html`<button class=${filter === project ? "on" : ""} @click=${choose}>
		${project} <span class="om-dim">${inStage(drawing.state.tasks, "inbox", project).length}</span>
	</button>`;
}

function topBar(drawing: Drawing) {
	const showView = (next: "list" | "board") => () => {
		view = next;
		draw();
	};

	const toggle = (event: Event) => {
		if (event.target instanceof HTMLInputElement) void setAutoDrain(event.target.checked);
	};

	return html`<div class="om-top">
		<b>orda</b>
		${repeat(
			[ALL, ...drawing.state.projects],
			(project) => project,
			(project) => filterButton(drawing, project),
		)}
		<button class=${view === "list" ? "on" : ""} @click=${showView("list")}>List</button>
		<button class=${view === "board" ? "on" : ""} @click=${showView("board")}>Board</button>
		<span class="sp"></span>
		<label class="om-dim">
			<input type="checkbox" .checked=${autoDrainOn(drawing.state, filter)} @change=${toggle} /> Auto-drain
		</label>
		<button class="pri" @click=${() => void runQueue()}>
			Run ready queue (${inStage(drawing.state.tasks, "ready", filter).length})
		</button>
	</div>`;
}

function captureHead(drawing: Drawing) {
	const pick = (event: Event) => {
		if (event.target instanceof HTMLSelectElement) captureProject = event.target.value;
	};

	const type = (event: Event) => {
		if (event.target instanceof HTMLInputElement) capture = event.target.value;
	};

	const enter = (event: KeyboardEvent) => {
		if (event.key === "Enter") void add();
	};

	return html`<div class="om-head om-capture">
		<select @change=${pick}>
			${repeat(
				drawing.state.projects,
				(project) => project,
				(project) => html`<option .value=${project} ?selected=${project === captureProject}>${project}</option>`,
			)}
		</select>
		<input placeholder="Capture: an idea or a todo, then Enter" .value=${capture} @input=${type} @keydown=${enter} />
	</div>`;
}

function taskRow(drawing: Drawing, task: StateTask, inList: boolean) {
	const parts = inList
		? [task.project, ageText(task.createdAt, drawing.now), parkedNote(task, drawing.state.settings)]
		: [task.project, ageText(task.createdAt, drawing.now)];

	const meta = parts.filter((part) => part !== "").join(" · ");
	const reason = badge(task);

	const check = (event: Event) => {
		event.stopPropagation();
		void move(task, { stage: checkboxStage(task) });
	};

	const chosen = drawing.selection?.task.id === task.id;

	return html`<div class="om-task ${chosen ? "sel" : ""}" @click=${() => select(task)}>
		${
			inList && hasCheckbox(task)
				? html`<input type="checkbox" .checked=${task.stage === "done"} @click=${check} />`
				: null
		}
		<div class="t">
			<div>${task.title}</div>
			<div class="m">${meta}</div>
		</div>
		${reason === "" ? null : html`<span class="om-r ${reason}">${reason}</span>`}
	</div>`;
}

function stageList(drawing: Drawing, stage: Stage, inList: boolean) {
	const tasks = inStage(drawing.state.tasks, stage, filter);

	return html`<div class="om-stage">
			<span>${stage} (${tasks.length})</span>
			${
				inList && stage === "inbox"
					? html`<span class="om-dim">decay ${decayDays(drawing.state.settings, filter)}d</span>`
					: null
			}
		</div>
		${repeat(
			tasks,
			(task) => task.id,
			(task) => taskRow(drawing, task, inList),
		)}`;
}

function tasksPane(drawing: Drawing) {
	const body =
		view === "list"
			? STAGES.map((stage) => stageList(drawing, stage, true))
			: html`<div class="om-cols">${STAGES.map((stage) => html`<div>${stageList(drawing, stage, false)}</div>`)}</div>`;

	return html`<div class="om-pane ${tab === "tasks" ? "show" : ""}">
		${captureHead(drawing)}
		<div class="om-body">${body}</div>
	</div>`;
}

function chatPane(drawing: Drawing) {
	return html`<div class="om-pane ${tab === "chat" ? "show" : ""}">
		<div class="om-head">
			chief of staff · project agent of ${agentTarget(filter, drawing.selection?.task)} · harness inspect
		</div>
		${chat}
	</div>`;
}

function todoBody({ task, draft }: Selection) {
	const type = (event: Event) => {
		if (event.target instanceof HTMLTextAreaElement) draft.text = event.target.value;
	};

	return html`<textarea
			rows="4"
			placeholder="Notes, a spec, or the item text for a ship run"
			.value=${draft.text}
			@input=${type}
			@change=${() => void save(task, draft)}
		></textarea>
		${
			task.parleySlug === null
				? null
				: html`<p class="om-dim">Contract: <code>~/.local/state/parley/${task.parleySlug}.json</code></p>`
		}
		${task.head === null ? null : html`<p class="om-dim">Landed: <code>${task.head}</code></p>`}
		<div class="om-row">
			${moves(task).map(
				(shown) =>
					html`<button @click=${() => void move(task, stageBody(shown.stage, task, draft))}>
						${shown.label} ${shown.key === null ? null : html`<span class="om-kbd">${shown.key}</span>`}
					</button>`,
			)}
			${canShip(task) ? html`<button class="pri" @click=${() => void ship(task, draft)}>Ship now</button>` : null}
		</div>`;
}

function detailPane(drawing: Drawing) {
	const { selection } = drawing;

	if (selection === undefined) {
		return html`<div class="om-pane ${tab === "detail" ? "show" : ""}">
			<div class="om-head">no task selected</div>
		</div>`;
	}

	const { task } = selection;
	const reason = badge(task);

	const content = html`<div class="om-head">
			${task.project} · ${task.stage} ${reason === "" ? null : html`<span class="om-r ${reason}">${reason}</span>`}
		</div>
		<div class="om-body">
			<h3>${task.title}</h3>
			${detailMode(task) === "todo" ? todoBody(selection) : null}
		</div>`;

	return html`<div class="om-pane ${tab === "detail" ? "show" : ""}">${content}</div>`;
}

function tabBar() {
	const show = (next: Tab) => () => {
		tab = next;

		if (next === "chat") view = "list";

		draw();
	};

	return html`<div class="om-tabs">
		<button class=${tab === "tasks" ? "on" : ""} @click=${show("tasks")}>Tasks</button>
		<button class=${tab === "chat" ? "on" : ""} @click=${show("chat")}>Chat</button>
		<button class=${tab === "detail" ? "on" : ""} @click=${show("detail")}>Detail</button>
	</div>`;
}

function page(drawing: Drawing) {
	return html`<div class="om">
		${topBar(drawing)} ${status === "" ? null : html`<div class="om-head">${status}</div>`}
		${error === "" ? null : html`<div class="om-head om-error">${error}</div>`}
		<div class="om-grid ${view === "board" ? "board" : ""}">
			${tasksPane(drawing)} ${view === "list" ? chatPane(drawing) : null} ${detailPane(drawing)}
		</div>
		${tabBar()}
	</div>`;
}

/** Mounts the inspect view of the agent target on the List, and closes it on the Board. */
function mountChat(task: StateTask | undefined): void {
	if (view === "board") {
		mounted?.view.close();
		mounted = null;

		return;
	}

	const target = agentTarget(filter, task);

	if (mounted?.target === target) return;

	mounted?.view.close();
	mounted = { target, view: mountInspect(chat, { project: target }) };
}

function draw(): void {
	if (state === null) {
		render(html`<div class="om"><div class="om-head">${status}</div></div>`, document.body);

		return;
	}

	const task = state.tasks.find((candidate) => candidate.id === selected);
	const selection = task === undefined ? undefined : { task, draft: keepDraft(lastDraft, task) };

	lastDraft = selection?.draft ?? null;
	render(page({ state, selection, now: Date.now() }), document.body);
	mountChat(task);
}

function onFrame(event: MessageEvent<string>): void {
	const next = parseState(event.data);

	if (next === null) {
		status = "the state stream sent a frame that the page cannot read";
	} else {
		state = next;
		status = "";

		if (!next.projects.includes(filter)) filter = ALL;

		if (!next.projects.includes(captureProject)) captureProject = next.projects[0] ?? "main";
	}

	draw();
}

function onKey(event: KeyboardEvent): void {
	const task = state?.tasks.find((candidate) => candidate.id === selected);

	const stage = keyStage(
		{
			key: event.key,
			metaKey: event.metaKey,
			ctrlKey: event.ctrlKey,
			altKey: event.altKey,
			defaultPrevented: event.defaultPrevented,
			inField: event.target instanceof Element && event.target.closest("input, textarea, select") !== null,
		},
		task,
	);

	if (task === undefined || stage === null) return;

	event.preventDefault();
	void move(task, stageBody(stage, task, lastDraft));
}

const stream = new EventSource("/api/state/stream");

stream.addEventListener("message", onFrame);

stream.addEventListener("error", () => {
	status = "the state stream is down: it connects again";
	draw();
});

window.addEventListener("keydown", onKey);

draw();
