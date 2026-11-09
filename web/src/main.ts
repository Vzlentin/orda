/**
 * The Orda page: the top bar with the project filter, the list of the tasks in their five stages, and the center pane
 * with the project agent of the filter. It follows `GET /api/state/stream`, and draws again on each frame. Each list is
 * keyed by task ID, so a row updates in place.
 */
import { type InspectView, mountInspect } from "/assets/inspect.js";
import { html, render } from "lit";
import { repeat } from "lit/directives/repeat.js";
import { STAGES, type Stage } from "../../src/store/schema.ts";
import { type PageState, type PageTask, parseState } from "./state.ts";

const DAY_MS = 86_400_000;

const ALL = "all";

let state: PageState | null = null;
let filter = ALL;
let status = "connecting to the state stream";
let mounted: { target: string; view: InspectView } | null = null;

/** The container of the inspect view. The view owns its children, and the same node stays across renders. */
const chat = document.createElement("div");

chat.className = "om-chat";

/** The module state that a drawing reads, with a state. */
type View = { state: PageState; filter: string; status: string };

/** The project whose agent the center pane shows: the filtered project, or `main` with `all`. */
function agentTarget(project: string): string {
	return project === ALL ? "main" : project;
}

/** Whether `task` belongs to the project `project`, where `all` takes every project. */
function inFilter(task: PageTask, project: string): boolean {
	return project === ALL || task.project === project;
}

/** The tasks of the stage `stage` in the project `project`. */
function inStage(tasks: readonly PageTask[], stage: Stage, project: string): PageTask[] {
	return tasks.filter((task) => task.stage === stage && inFilter(task, project));
}

/** The number of inbox tasks of `project`. */
function inboxCount(tasks: readonly PageTask[], project: string): number {
	return inStage(tasks, "inbox", project).length;
}

/** The reason of an inbox task, `running` or `done` for those stages, else an empty string. */
function badge(task: PageTask): string {
	if (task.reason !== null) return task.reason;

	if (task.stage === "running" || task.stage === "done") return task.stage;

	return "";
}

/** The age of `task` from its creation: `today`, else `<n>d`. */
function ageText(task: PageTask, now: number): string {
	const days = Math.max(0, Math.floor((now - task.createdAt) / DAY_MS));

	return days === 0 ? "today" : `${days}d`;
}

/** Why a backlog task is there, or an empty string for a task of another stage. */
function parkedNote(task: PageTask): string {
	if (task.parked === "move") return "parked";

	if (task.parked === "decay") return `aged out of the inbox after ${task.inboxDecayDays} days`;

	return "";
}

function filterButton(view: View, project: string) {
	const select = () => {
		filter = project;
		draw();
	};

	return html`<button class=${view.filter === project ? "on" : ""} @click=${select}>
		${project} <span class="om-dim">${inboxCount(view.state.tasks, project)}</span>
	</button>`;
}

function taskRow(task: PageTask, now: number) {
	const meta = [task.project, ageText(task, now), parkedNote(task)].filter((part) => part !== "").join(" · ");
	const reason = badge(task);

	return html`<div class="om-task">
		<div class="t">
			<div>${task.title}</div>
			<div class="m">${meta}</div>
		</div>
		${reason === "" ? null : html`<span class="om-r ${reason}">${reason}</span>`}
	</div>`;
}

function stageList(view: View, stage: Stage, now: number) {
	const tasks = inStage(view.state.tasks, stage, view.filter);
	const shown = stage === "inbox" ? view.state.projects.find((project) => project.name === view.filter) : undefined;

	return html`<div class="om-stage">
			<span>${stage} (${tasks.length})</span>
			${shown === undefined ? null : html`<span class="om-dim">decay ${shown.inboxDecayDays}d</span>`}
		</div>
		${repeat(
			tasks,
			(task) => task.id,
			(task) => taskRow(task, now),
		)}`;
}

function page(view: View) {
	const now = Date.now();

	return html`<div class="om">
		<div class="om-top">
			<b>orda</b>
			${repeat(
				[ALL, ...view.state.projects.map((project) => project.name)],
				(project) => project,
				(project) => filterButton(view, project),
			)}
		</div>
		${view.status === "" ? null : html`<div class="om-head">${view.status}</div>`}
		<div class="om-grid">
			<div class="om-pane">
				<div class="om-body">${STAGES.map((stage) => stageList(view, stage, now))}</div>
			</div>
			<div class="om-pane">
				<div class="om-head">project agent of ${agentTarget(view.filter)}</div>
				${chat}
			</div>
		</div>
	</div>`;
}

function draw(): void {
	const shown =
		state === null ? html`<div class="om"><div class="om-head">${status}</div></div>` : page({ state, filter, status });

	render(shown, document.body);

	if (state === null) return;

	const target = agentTarget(filter);

	if (mounted?.target === target) return;

	mounted?.view.close();
	mounted = { target, view: mountInspect(chat, { project: target }) };
}

function onFrame(event: MessageEvent<string>): void {
	const next = parseState(event.data);

	if (next === null) {
		status = "the state stream sent a frame that the page cannot read";
	} else {
		state = next;
		status = "";

		if (!next.projects.some((project) => project.name === filter)) filter = ALL;
	}

	draw();
}

const stream = new EventSource("/api/state/stream");

stream.addEventListener("message", onFrame);

stream.addEventListener("error", () => {
	status = "the state stream is down: it connects again";
	draw();
});

draw();
