/**
 * The Orda database of a project, `statePaths(project).dir/orda.sqlite`, next to the host store `durable.sqlite`, which
 * Orda never opens. The file uses WAL mode and a busy timeout of 5 s, so the server and the CLI can write at the same
 * time.
 */
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import type { DatabaseSync } from "node:sqlite";
import { checkProject, MAIN_PROJECT, readProjects } from "@vzlentin/harness/projects";
import { statePaths } from "@vzlentin/harness/protocol";
import { Type } from "typebox";
import { Value } from "typebox/value";
import { schemaError } from "../parley/check.ts";
import { SCHEMA_SQL, SCHEMA_VERSION } from "./schema.ts";

// Node 22 warns once that `node:sqlite` is experimental, as the module loads, on the stderr of the command. The warning
// tells a user nothing, so the load mutes warnings, and only for its own duration. This works only while this module is
// the first of the command to load `node:sqlite`.
// oxlint-disable-next-line typescript/unbound-method -- the method goes back on `process` as it was.
const { emitWarning } = process;

process.emitWarning = () => {};

const sqlite = process.getBuiltinModule("node:sqlite");

process.emitWarning = emitWarning;

/**
 * The open database of one project. `withStore` opens it and closes it. After `openStore`, close it with
 * `store.db.close()`.
 */
export type Store = { readonly project: string; readonly path: string; readonly db: DatabaseSync };

/** The project or the task does not exist, so that the CLI can exit 4 and a route can give 404. */
export class NotFound extends Error {}

/**
 * The task cannot take the action in its current state, such as a drain of a task that is not in `ready`, or a merge
 * that is not a fast-forward, so that a route can give 409. The CLI exits 1.
 */
export class Conflict extends Error {
	constructor(message: string, options?: ErrorOptions) {
		super(message, options);
		this.name = "Conflict";
	}
}

/** No harness project has the name `project`. */
export class ProjectNotFound extends NotFound {
	readonly project: string;

	constructor(project: string, cause: Error) {
		super(`${JSON.stringify(project)}: no such harness project`, { cause });
		this.name = "ProjectNotFound";
		this.project = project;
	}
}

/**
 * The message of the error `cause`, on one line, for a CLI error line or the `error` of an HTTP reply. The message is
 * trimmed, and each line break, with the white space around it, becomes one space: an argument, a project name in
 * `projects.json` or the stderr of a start can hold line breaks.
 */
export function errorLine(cause: unknown): string {
	const message = cause instanceof Error ? cause.message : String(cause);

	return message.trim().replace(/\s*\n\s*/g, " ");
}

const UserVersion = Type.Object({ user_version: Type.Integer() });

/** The projects that a read or a drain of all projects covers, in order: `main`, then each project of `readProjects()`. */
export function allProjects(): string[] {
	return [MAIN_PROJECT, ...Object.keys(readProjects())];
}

/**
 * Opens the database of `project`, after `checkProject` accepts the name. It creates the folder and the file when they
 * are missing, and the tables when the file has version 0. An unknown project throws `ProjectNotFound`, and a bad
 * `projects.json` throws its own error. A file with a version other than 0 or 1 throws, and the open does not change it.
 */
export function openStore(project: string): Store {
	const projects = readProjects();

	try {
		checkProject(project, projects);
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		// With a given `projects`, `checkProject` throws only for an unknown name.
		throw new ProjectNotFound(project, cause);
	}

	const dir = statePaths(project).dir;
	const path = join(dir, "orda.sqlite");

	mkdirSync(dir, { recursive: true });

	const db = new sqlite.DatabaseSync(path, { timeout: 5_000 });

	try {
		prepareSchema(db, path);
	} catch (cause) {
		db.close();

		throw cause;
	}

	return { project, path, db };
}

/** Runs `run` on the database of `project`, opened with `openStore`, and closes the database once `run` settles. */
export async function withStore<T>(project: string, run: (store: Store) => T | Promise<T>): Promise<T> {
	const store = openStore(project);

	try {
		return await run(store);
	} finally {
		store.db.close();
	}
}

/**
 * Runs `run` in a `BEGIN IMMEDIATE` transaction, which takes the write lock before the first read, and gives its
 * result. An error rolls the transaction back and throws again.
 */
export function writeTransaction<T>(db: DatabaseSync, run: () => T): T {
	db.exec("BEGIN IMMEDIATE");

	try {
		const result = run();

		db.exec("COMMIT");

		return result;
	} catch (cause) {
		if (db.isTransaction) db.exec("ROLLBACK");

		throw cause;
	}
}

/** Checks the version before the WAL switch, so that a file of another version stays as it is. */
function prepareSchema(db: DatabaseSync, path: string): void {
	const version = userVersion(db, path);

	db.exec("PRAGMA journal_mode = WAL");

	if (version === SCHEMA_VERSION) return;

	writeTransaction(db, () => {
		// Another process can create the tables between the first read and the write lock.
		if (userVersion(db, path) === SCHEMA_VERSION) return;

		db.exec(SCHEMA_SQL);
		db.exec(`PRAGMA user_version = ${SCHEMA_VERSION}`);
	});
}

/** The version of the file: 0 for a new file, or `SCHEMA_VERSION`. Another version throws. */
function userVersion(db: DatabaseSync, path: string): number {
	const row = db.prepare("PRAGMA user_version").get();

	if (!Value.Check(UserVersion, row)) {
		throw new Error(`${path}: PRAGMA user_version: ${schemaError(UserVersion, Value.Errors(UserVersion, row))}`);
	}

	const version = row.user_version;

	if (version !== 0 && version !== SCHEMA_VERSION) {
		throw new Error(`${path}: schema version ${version}, expected ${SCHEMA_VERSION} or a new file`);
	}

	return version;
}
