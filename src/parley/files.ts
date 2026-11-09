/**
 * The parley files, `${XDG_STATE_HOME:-$HOME/.local/state}/parley/<slug>.json`. The parley skill owns them; Orda reads
 * and writes them with the same rules.
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { assertParley, assertSlug, type Parley } from "./check.ts";

/** The parleys of the folder, in slug order, and one warning line for each file that the list skipped. */
export type ParleyList = { parleys: Parley[]; warnings: string[] };

/** The file of the parley does not exist, so that a route can give 404. */
export class ParleyNotFound extends Error {
	readonly slug: string;
	readonly path: string;

	constructor(slug: string, path: string) {
		super(`${path}: no such parley`);
		this.name = "ParleyNotFound";
		this.slug = slug;
		this.path = path;
	}
}

/**
 * The folder of the parley files: `$XDG_STATE_HOME/parley`, or `~/.local/state/parley` when `XDG_STATE_HOME` is unset
 * or empty. It reads the environment at each call.
 */
export function parleyDir(): string {
	return join(process.env.XDG_STATE_HOME || join(homedir(), ".local/state"), "parley");
}

/** The checked parley of `slug`. A missing file throws `ParleyNotFound`, and a bad file throws one line with its path. */
export function readParley(slug: string): Parley {
	const path = parleyPath(slug);
	let text: string;

	try {
		text = readFileSync(path, "utf8");
	} catch (cause) {
		if (hasCode(cause, "ENOENT")) throw new ParleyNotFound(slug, path);

		throw cause;
	}

	return parseParley(text, path, slug);
}

/**
 * Each parley of `parleyDir()`, in the code-unit order of the slugs, or none when the folder does not exist. A file
 * that does not parse or does not pass the check is skipped, and its error line is a warning. Other read errors throw.
 */
export function listParleys(): ParleyList {
	const dir = parleyDir();
	const list: ParleyList = { parleys: [], warnings: [] };
	let names: string[];

	try {
		names = readdirSync(dir);
	} catch (cause) {
		if (hasCode(cause, "ENOENT")) return list;

		throw cause;
	}

	const slugs: string[] = [];

	for (const name of names) if (name.endsWith(".json")) slugs.push(basename(name, ".json"));

	// A sort by file name would put a-b.json before a.json, as "-" comes before ".".
	slugs.sort();

	for (const slug of slugs) {
		const path = join(dir, `${slug}.json`);
		const text = readFileSync(path, "utf8");

		try {
			list.parleys.push(parseParley(text, path, slug));
		} catch (cause) {
			if (!(cause instanceof Error)) throw cause;

			list.warnings.push(cause.message);
		}
	}

	return list;
}

/**
 * Checks `parley`, creates the folder when it is missing, and writes `<slug>.json` as JSON with tabs and a final
 * newline. A bad parley throws one line with the path of its file, and no file or folder changes.
 */
export function writeParley(parley: Parley): void {
	const path = parleyPath(parley.slug);

	assertParley(parley, path, parley.slug);
	mkdirSync(dirname(path), { recursive: true });
	writeFileSync(path, `${JSON.stringify(parley, null, "\t")}\n`);
}

function parleyPath(slug: string): string {
	assertSlug(slug);

	return join(parleyDir(), `${slug}.json`);
}

/** The checked parley in `text`, the content of the file `path` of `slug`. */
function parseParley(text: string, path: string, slug: string): Parley {
	let value: unknown;

	try {
		value = JSON.parse(text);
	} catch (cause) {
		if (!(cause instanceof SyntaxError)) throw cause;

		// V8 quotes the source in the message, with its line breaks.
		throw new Error(`${path}: not valid JSON: ${cause.message.replace(/\s+/g, " ")}`);
	}

	assertParley(value, path, slug);

	return value;
}

/** Whether `cause` is a Node.js system error with the code `code`, such as `ENOENT`. */
function hasCode(cause: unknown, code: string): boolean {
	return cause instanceof Error && "code" in cause && cause.code === code;
}
