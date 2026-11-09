/**
 * The temporary state and the helpers of the store tests, the server tests and the CLI tests. Each test file calls
 * `useTempState()` at its top level, so that each of its tests gets its own `HOME`, XDG folders, `projects.json` and
 * fake `Date`.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import type { ListedRun } from "@vzlentin/workflows/runs";
import { afterEach, beforeEach, expect, vi } from "vite-plus/test";
import type { Parley } from "../../src/parley/check.ts";
import { openStore, type Store } from "../../src/store/database.ts";
import type { PlaceColumns, Task } from "../../src/store/schema.ts";
import { createTask, listTasks, type NewTask, type RunColumns } from "../../src/store/tasks.ts";
import { RunNotFound, type RunResult, type RunView, type WorkflowsPort } from "../../src/store/workflows.ts";

export const T0 = Date.UTC(2026, 10, 1);

export const DAY = 86_400_000;

export const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

export const RUNNING: PlaceColumns = { stage: "running", reason: null, parked: null };

export const TO_MERGE: PlaceColumns = { stage: "inbox", reason: "to-merge", parked: null };

/** A result with a branch to merge. */
export const SHIPPED = { status: "shipped", branch: "ship/tab-bar", head: "abc123" };

let root: string;
let databases: DatabaseSync[] = [];

/**
 * Registers the hooks of the temporary state in the calling test file: before each test, a new temporary folder as
 * `HOME`, with the XDG folders in it, a `projects.json` with the project `orda`, and the fake `Date` at `T0`. After each
 * test, the hooks close the databases and delete the folder.
 */
export function useTempState(): void {
	beforeEach(() => {
		root = mkdtempSync(join(tmpdir(), "orda-store-"));
		vi.stubEnv("HOME", root);
		vi.stubEnv("XDG_STATE_HOME", join(root, "state"));
		vi.stubEnv("XDG_CONFIG_HOME", join(root, "config"));
		writeProjects(JSON.stringify({ orda: join(root, "repo") }));
		vi.useFakeTimers({ toFake: ["Date"] });
		vi.setSystemTime(T0);
	});

	afterEach(() => {
		for (const db of databases) if (db.isOpen) db.close();

		databases = [];
		vi.useRealTimers();
		vi.unstubAllEnvs();
		rmSync(root, { recursive: true, force: true });
	});
}

/** The temporary folder of the current test, which is also its `HOME`. */
export function tempRoot(): string {
	return root;
}

export function writeProjects(text: string): void {
	mkdirSync(join(root, "config", "harness"), { recursive: true });
	writeFileSync(join(root, "config", "harness", "projects.json"), text);
}

/** The file of the project `orda`, from the contract: `statePaths("orda").dir/orda.sqlite`. */
export function ordaFile(): string {
	return join(root, "state", "harness", "orda", "orda.sqlite");
}

export function open(project = "orda"): Store {
	const store = openStore(project);

	databases.push(store.db);

	return store;
}

/** A second connection on `path`, with no Orda code in between. */
export function raw(path = ordaFile()): DatabaseSync {
	const db = new DatabaseSync(path);

	databases.push(db);

	return db;
}

/** The rows that the connection of `store` has changed since it opened, also with the same values. */
export function changes(store: Store): number {
	return Number(store.db.prepare("SELECT total_changes() AS n").get()?.n);
}

/** The error of the rejection of `promise`, which must be one line. */
export async function rejectionOf<T>(promise: Promise<T>): Promise<Error> {
	try {
		await promise;
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		expect(cause.message).not.toMatch(/\n/);

		return cause;
	}

	throw new Error("expected a rejection");
}

export function errorOf(run: () => void): Error {
	try {
		run();
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		expect(cause.message).not.toMatch(/\n/);

		return cause;
	}

	throw new Error("expected an error");
}

/** The input of a capture by the user: a todo task of the inbox. */
export function todo(title = "Fix the tab bar"): NewTask {
	return { title, origin: "user", place: { stage: "inbox", reason: "todo" } };
}

export function capture(store: Store, title?: string): Task {
	return createTask(store, todo(title));
}

export function taskOf(store: Store, id: string): Task {
	const task = listTasks(store).find((candidate) => candidate.id === id);

	if (task === undefined) throw new Error(`no task ${id}`);

	return task;
}

/** A parley with one decision that has an own answer, and `design_sense`, so that it is valid as open and as contract. */
export function parleyOf(slug: string, status: Parley["status"] = "open"): Parley {
	return {
		slug,
		status,
		title: `The ${slug} parley`,
		goal: "Decide the first tab.",
		design_sense: "one pane at a time",
		decisions: [
			{
				n: 1,
				title: "First tab",
				kind: "your call",
				options: [
					{ key: "a", label: "the inbox" },
					{ key: "b", label: "the agent" },
				],
				plan: "a",
				answer: "own",
				label: "the inbox and the agent",
				words: ["keep the `inbox` first"],
			},
		],
	};
}

/** The task that the sync of `main` creates at `time` for the open parley `slug`. */
export function newParleyTask(slug: string, time = T0): Task {
	return {
		id: expect.stringMatching(UUID),
		title: `The ${slug} parley`,
		body: "",
		stage: "inbox",
		reason: "parley",
		parked: null,
		origin: "parley",
		parleySlug: slug,
		runId: null,
		runStatus: null,
		branch: null,
		head: null,
		createdAt: time,
		updatedAt: time,
	};
}

/**
 * A workflows port with the runs, the results and the run views that a test gives. It records each result read, each
 * start, each stop, each resume and each prune. The run ID of the nth start is `started-<n>`.
 */
export class FakeWorkflows implements WorkflowsPort {
	/** The runs of each project, newest run ID first, as `projectRuns` gives them. */
	readonly runs = new Map<string, readonly ListedRun[]>();

	/** The result of each run. */
	readonly results = new Map<string, RunResult>();

	/** The IDs of the runs whose result was read, in order. */
	readonly reads: string[] = [];

	/** Runs in each list of the runs, before the list gives the runs. */
	beforeRuns = async (): Promise<void> => {};

	/** The starts, in order, each with its project and its work item. */
	readonly starts: { project: string; item: string }[] = [];

	/** The prunes, in order. */
	readonly prunes: { project: string; runId: string; repository: string }[] = [];

	/** Runs in each result read, before the read gives the result. */
	beforeResult = async (): Promise<void> => {};

	/** Runs in each start, after the start is recorded and before it gives its run ID. A throw fails the start. */
	beforeStart = async (): Promise<void> => {};

	/** Runs in each prune, after the prune is recorded. A throw fails the prune. */
	beforePrune = async (): Promise<void> => {};

	/** The view of each run. A run with no view is gone. */
	readonly views = new Map<string, RunView>();

	/** Runs in each view read, before the read gives the view. */
	beforeView = async (): Promise<void> => {};

	/** The run IDs of the stops, in order. */
	readonly stops: string[] = [];

	/** The resumes, in order, each with its run ID and its answer. */
	readonly resumes: { runId: string; answer: string | undefined }[] = [];

	/** Runs in each stop and each resume, after it is recorded. A throw fails the command. */
	beforeCommand = async (): Promise<void> => {};

	async projectRuns(project: string): Promise<readonly ListedRun[]> {
		await this.beforeRuns();

		return this.runs.get(project) ?? [];
	}

	async runResult(runId: string): Promise<RunResult> {
		this.reads.push(runId);
		await this.beforeResult();

		return this.results.get(runId);
	}

	async runView(runId: string): Promise<RunView> {
		await this.beforeView();

		const view = this.views.get(runId);

		if (view === undefined) throw new RunNotFound(`no run ${runId}`);

		return view;
	}

	async startShip(project: string, item: string): Promise<string> {
		const runId = `started-${this.starts.push({ project, item })}`;

		await this.beforeStart();

		return runId;
	}

	async stopRun(runId: string): Promise<void> {
		this.stops.push(runId);
		await this.beforeCommand();
	}

	async resumeRun(runId: string, answer: string | undefined): Promise<void> {
		this.resumes.push({ runId, answer });
		await this.beforeCommand();
	}

	async pruneRun(project: string, runId: string, repository: string): Promise<void> {
		this.prunes.push({ project, runId, repository });
		await this.beforePrune();
	}
}

/** Runs `git <args>` in `cwd`, and gives its stdout with no white space at the end. */
export function gitIn(cwd: string, ...args: string[]): string {
	return execFileSync("git", args, { cwd, encoding: "utf8" }).trimEnd();
}

/** Writes `file` in `repository` and commits it. */
export function commit(repository: string, file: string): void {
	writeFileSync(join(repository, file), `${file}\n`);
	gitIn(repository, "add", file);
	gitIn(repository, "commit", "-q", "-m", file);
}

/**
 * The folder of the project `orda`, a repository on `main` with the branch `ship/tab-bar` one commit ahead. It sets the
 * Git environment of the test first: no system configuration, and a fixed author and committer.
 */
export function repositoryOf(): string {
	const repository = join(root, "repo");

	vi.stubEnv("GIT_CONFIG_NOSYSTEM", "1");
	vi.stubEnv("GIT_AUTHOR_NAME", "Orda");
	vi.stubEnv("GIT_AUTHOR_EMAIL", "orda@example.com");
	vi.stubEnv("GIT_COMMITTER_NAME", "Orda");
	vi.stubEnv("GIT_COMMITTER_EMAIL", "orda@example.com");
	mkdirSync(repository);
	gitIn(repository, "init", "-q", "-b", "main");
	commit(repository, "README.md");
	gitIn(repository, "switch", "-q", "-c", "ship/tab-bar");
	commit(repository, "tab-bar.md");
	gitIn(repository, "switch", "-q", "main");

	return repository;
}

/** A fake port that lists `runs` in the project `orda`. */
export function ordaRuns(...runs: ListedRun[]): FakeWorkflows {
	const fake = new FakeWorkflows();

	fake.runs.set("orda", runs);

	return fake;
}

/** A root run as `projectRuns` lists it, with the title `Run <runId>`, and its run status as its shown status. */
export function listed(runId: string, run: ListedRun["run"]): ListedRun {
	return { runId, workflow: "ship", title: `Run ${runId}`, status: run, repository: null, run };
}

/** The task that the run sync creates at `time` for the run `runId`, in `place`, with the run columns `run`. */
export function newRunTask(runId: string, place: PlaceColumns, run: RunColumns, time = T0): Task {
	return {
		id: expect.stringMatching(UUID),
		title: `Run ${runId}`,
		body: "",
		...place,
		origin: "run",
		parleySlug: null,
		runId,
		...run,
		createdAt: time,
		updatedAt: time,
	};
}
