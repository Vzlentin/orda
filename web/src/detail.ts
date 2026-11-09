/**
 * The detail pane of the page: the selected task in its mode (a todo, a parley, a branch to merge or a run), or the
 * conversation of a run line. The views take the data and the actions, and keep no state of their own.
 */
import { html } from "lit";
import { repeat } from "lit/directives/repeat.js";
import { type DecisionCard, decisionCards } from "./parley.ts";
import {
	answerResumeBody,
	type ConversationTarget,
	type ResumeBody,
	type RunAction,
	type RunFrame,
	type RunLine,
	runActions,
} from "./run.ts";
import type { StateTask } from "./state.ts";
import { badge, canShip, type Draft, detailMode, moves, stageBody, type TaskPatchBody } from "./tasks.ts";

/** The selected task and the draft of its body. */
export type Selection = { task: StateTask; draft: Draft };

/** What the run pane knows of the run stream: its last view, the draft of the answer, and its status line. */
export type RunRecord = { view: RunFrame | null; answer: string; status: string };

/** The place of a pane error: the card of the decision `n` of a parley, the merge, or the run. */
export type PaneSpot = number | "merge" | "run";

/** The error of a place in the pane of the task `taskId`. */
export type PaneError = { taskId: string; at: PaneSpot; text: string };

/** The calls of the detail pane. */
export type DetailActions = {
	save(task: StateTask, draft: Draft): void;
	move(task: StateTask, body: TaskPatchBody): void;
	ship(task: StateTask, draft: Draft): void;
	answer(task: StateTask, slug: string, n: number, key: string): void;
	merge(task: StateTask): void;
	stop(task: StateTask, runId: string): void;
	resume(task: StateTask, runId: string, record: RunRecord, body: ResumeBody): void;
	openConversation(task: StateTask, line: RunLine): void;
	back(): void;
	redraw(): void;
};

/** What the detail pane draws. */
export type Detail = {
	selection: Selection | undefined;
	conversation: ConversationTarget | null;
	run: RunRecord | null;
	error: PaneError | null;
	shown: boolean;
	chat: HTMLElement;
	actions: DetailActions;
};

/** The error line of `at` in the pane of `task`, or nothing. */
function errorLine(detail: Detail, task: StateTask, at: PaneSpot) {
	const { error } = detail;

	return error?.taskId === task.id && error.at === at ? html`<p class="om-error">${error.text}</p>` : null;
}

function todoBody(detail: Detail, { task, draft }: Selection) {
	const { actions } = detail;

	const type = (event: Event) => {
		if (event.target instanceof HTMLTextAreaElement) draft.text = event.target.value;
	};

	return html`<textarea
			rows="4"
			placeholder="Notes, a spec, or the item text for a ship run"
			.value=${draft.text}
			@input=${type}
			@change=${() => actions.save(task, draft)}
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
					html`<button @click=${() => actions.move(task, stageBody(shown.stage, task, draft))}>
						${shown.label} ${shown.key === null ? null : html`<span class="om-kbd">${shown.key}</span>`}
					</button>`,
			)}
			${canShip(task) ? html`<button class="pri" @click=${() => actions.ship(task, draft)}>Ship now</button>` : null}
		</div>`;
}

function decisionCard(detail: Detail, task: StateTask, slug: string, card: DecisionCard) {
	return html`<div class="om-card">
		<b>${card.heading}</b>
		${card.tension === null ? null : html`<p class="om-dim">${card.tension}</p>`}
		${card.own === null ? null : html`<p>Own answer: ${card.own}</p>`}
		<div class="opts">
			${repeat(
				card.options,
				(option) => option.key,
				(option) =>
					html`<button
						class=${option.on ? "on" : ""}
						@click=${() => detail.actions.answer(task, slug, card.n, option.key)}
					>
						${option.text}${option.plan ? html`<span class="om-dim"> · plan</span>` : null}
					</button>`,
			)}
		</div>
		${errorLine(detail, task, card.n)}
	</div>`;
}

function parleyBody(detail: Detail, task: StateTask) {
	const { parley } = task;

	if (parley === null) return html`<p class="om-dim">Parley <code>${task.parleySlug ?? ""}</code></p>`;

	return html`<p class="om-dim">Parley <code>${parley.slug}</code> · ${parley.status}</p>
		${repeat(
			decisionCards(parley),
			(card) => card.n,
			(card) => decisionCard(detail, task, parley.slug, card),
		)}`;
}

function mergeBody(detail: Detail, task: StateTask) {
	const stat = task.merge?.diffStat ?? "";

	return html`<p><code>${task.branch ?? ""}</code> at <code>${task.head ?? ""}</code></p>
		${stat === "" ? null : html`<p class="om-dim">${stat}</p>`}
		<div class="om-row">
			<button class="pri" @click=${() => detail.actions.merge(task)}>Merge (ff-only) and prune</button>
		</div>
		${errorLine(detail, task, "merge")}`;
}

function runEnd(view: RunFrame) {
	if (view.end === null) return null;

	if ("error" in view.end) return html`<p class="om-error">${view.end.error}</p>`;

	return view.end.report.map((line) => html`<p>${line}</p>`);
}

function runAction(detail: Detail, task: StateTask, runId: string, record: RunRecord, action: RunAction) {
	const { actions } = detail;

	if (action.kind === "stop") return html`<button @click=${() => actions.stop(task, runId)}>Stop</button>`;

	if (action.kind === "resume") {
		return html`<button @click=${() => actions.resume(task, runId, record, {})}>Resume</button>`;
	}

	if (action.kind === "none") return null;

	const type = (event: Event) => {
		if (event.target instanceof HTMLInputElement) record.answer = event.target.value;

		actions.redraw();
	};

	const body = answerResumeBody(record.answer);

	return html`${action.question === null ? null : html`<span>${action.question}</span>`}
		<input placeholder="Your answer" .value=${record.answer} @input=${type} />
		<button
			class="pri"
			?disabled=${body === null}
			@click=${() => {
				if (body !== null) actions.resume(task, runId, record, body);
			}}
		>
			Resume
		</button>`;
}

function runLine(detail: Detail, task: StateTask, line: RunLine) {
	return html`<div class="om-step">
		<span>${line.text}</span>
		${
			line.conversation === null
				? null
				: html`<button class="om-pill" @click=${() => detail.actions.openConversation(task, line)}>
						#${line.conversation}
					</button>`
		}
	</div>`;
}

function runBody(detail: Detail, task: StateTask) {
	const { runId } = task;

	if (runId === null) return html`<p class="om-dim">This task has no run ID.</p>`;

	const record = detail.run;
	const view = record?.view ?? null;

	return html`${record === null || record.status === "" ? null : html`<p class="om-dim">${record.status}</p>`}
	${
		record === null || view === null
			? null
			: html`<p class="om-dim">${view.workflow} · <code>${view.runId}</code></p>
					${view.lines.map((line) => runLine(detail, task, line))} ${runEnd(view)}
					<div class="om-row">${runAction(detail, task, runId, record, runActions(view))}</div>`
	}
	${errorLine(detail, task, "run")}`;
}

function modeBody(detail: Detail, selection: Selection) {
	const mode = detailMode(selection.task);

	if (mode === "parley") return parleyBody(detail, selection.task);

	if (mode === "merge") return mergeBody(detail, selection.task);

	if (mode === "run") return runBody(detail, selection.task);

	return todoBody(detail, selection);
}

function conversationPane(detail: Detail, target: ConversationTarget) {
	return html`<div class="om-pane ${detail.shown ? "show" : ""}">
		<div class="om-head">
			<button @click=${() => detail.actions.back()}>← back</button> conversation #${target.conversation} · harness
			inspect
		</div>
		${detail.chat}
	</div>`;
}

/** The right pane: the conversation of a run line when one is open, else the selected task, else a note. */
export function detailPane(detail: Detail) {
	const { selection } = detail;

	if (detail.conversation !== null) return conversationPane(detail, detail.conversation);

	if (selection === undefined) {
		return html`<div class="om-pane ${detail.shown ? "show" : ""}">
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
			${modeBody(detail, selection)}
		</div>`;

	return html`<div class="om-pane ${detail.shown ? "show" : ""}">${content}</div>`;
}
