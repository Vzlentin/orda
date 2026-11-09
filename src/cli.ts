#!/usr/bin/env node
/**
 * The `orda` command: the `serve` command, and the `task` and `queue` commands on the store of each project, with the
 * real workflows port. It is the only code that reads `process.argv` and sets the exit code: 2 for bad usage, 4 for an
 * unknown task or project, 1 for another error.
 */
import { type ParseArgsOptionsConfig, parseArgs } from "node:util";
import { resolveBindHosts } from "@vzlentin/harness/inspect";
import { MAIN_PROJECT } from "@vzlentin/harness/projects";
import { HARNESS_PROJECT } from "@vzlentin/harness/protocol";
import { Type } from "typebox";
import { Value } from "typebox/value";
import { agentSender } from "./server/agent.ts";
import { isAddress } from "./server/http.ts";
import { startServer } from "./server/server.ts";
import { errorLine, NotFound, withStore } from "./store/database.ts";
import { drain, drainAll } from "./store/drain.ts";
import { STAGES, Stage } from "./store/schema.ts";
import { readState, type StateTask } from "./store/state.ts";
import { createTask, moveTask } from "./store/tasks.ts";
import { setWorkflowsEntry, workflowsPort } from "./store/workflows.ts";

const USAGE = `usage: orda serve [--port <n>] [--host <ip> | --tailscale]
       orda task list [--project <p> | --all] [--stage <s>] [--json]
       orda task add <title> [--project <p>] [--body <text>]
       orda task move <id> <stage> [--project <p>]
       orda queue run [--project <p> | --all]`;

/** The port of `serve` without `--port`. */
const SERVE_PORT = 7502;

const STRING = { type: "string" } as const;

const BOOLEAN = { type: "boolean" } as const;

/** An error of `parseArgs`, which is bad usage. */
const ParseArgsError = Type.Object({ code: Type.String({ pattern: "^ERR_PARSE_ARGS_" }), message: Type.String() });

/** Bad usage: the command prints the reason and the usage, and exits 2. */
class UsageError extends Error {}

/** Runs the command of `argv`, prints its errors on stderr, and gives the exit code. */
async function main(argv: readonly string[]): Promise<number> {
	try {
		await run(argv);

		return 0;
	} catch (cause) {
		const line = `orda: ${errorLine(cause)}`;

		if (cause instanceof UsageError) {
			console.error(`${line}\n${USAGE}`);

			return 2;
		}

		console.error(line);

		return cause instanceof NotFound ? 4 : 1;
	}
}

/** Runs the command that the first two words of `argv` name, with the other words. */
async function run(argv: readonly string[]): Promise<void> {
	const [group, command, ...args] = argv;

	if (group === undefined) throw new UsageError("missing command");

	if (group === "serve") return serve(argv.slice(1));

	switch (`${group} ${command}`) {
		case "task list":
			return taskList(args);
		case "task add":
			return taskAdd(args);
		case "task move":
			return taskMove(args);
		case "queue run":
			return queueRun(args);
		default:
			throw new UsageError(`unknown command: ${argv.slice(0, 2).join(" ")}`);
	}
}

/**
 * `serve`: sets the `workflows` entry, then serves the routes on each address, prints one URL line for each, and runs
 * until `SIGINT` or `SIGTERM`. Bad usage writes nothing.
 */
async function serve(args: string[]): Promise<void> {
	const { values } = parse(args, 0, { port: STRING, host: STRING, tailscale: BOOLEAN });
	const { host, tailscale } = values;
	const port = values.port === undefined ? SERVE_PORT : portOf(values.port);

	if (host !== undefined && tailscale === true) throw new UsageError("--host and --tailscale exclude each other");

	if (host !== undefined && !isAddress(host)) {
		throw new UsageError(`--host: expected an IP address or localhost: ${host}`);
	}

	const hosts = await resolveBindHosts({ host, tailscale });

	setWorkflowsEntry();

	const server = await startServer({ workflows: workflowsPort, agent: agentSender, start: true, hosts, port });

	for (const url of server.urls) console.log(url);

	for (const signal of ["SIGINT", "SIGTERM"] as const) {
		process.once(signal, () => void server.close().then(() => process.exit(0)));
	}
}

/** `task list`: reads the state, prints its tasks on stdout, then its warnings on stderr. */
async function taskList(args: string[]): Promise<void> {
	const { values } = parse(args, 0, { project: STRING, all: BOOLEAN, stage: STRING, json: BOOLEAN });
	const project = scopeOf(values.project, values.all);
	const stage = values.stage === undefined ? undefined : stageOf(values.stage);
	const state = await readState(workflowsPort, project);
	const tasks = stage === undefined ? state.tasks : state.tasks.filter((task) => task.stage === stage);

	if (values.json === true) console.log(JSON.stringify(tasks));
	else for (const task of tasks) console.log(taskLine(task));

	for (const warning of state.warnings) console.error(warning);
}

/** `task add`: creates a todo task in the inbox, and prints its ID. */
async function taskAdd(args: string[]): Promise<void> {
	const { values, positionals } = parse(args, 1, { project: STRING, body: STRING });
	const title = required(positionals[0], "title");
	const origin = agentProject() === undefined ? "user" : "agent";

	const task = await withStore(projectOf(values.project), (store) =>
		createTask(store, { title, body: values.body ?? "", origin, place: { stage: "inbox", reason: "todo" } }),
	);

	console.log(task.id);
}

/** `task move`: moves a task with the store move, which starts its run when it goes to `ready` with auto-drain. */
async function taskMove(args: string[]): Promise<void> {
	const { values, positionals } = parse(args, 2, { project: STRING });
	const id = required(positionals[0], "task ID");
	const stage = stageOf(required(positionals[1], "stage"));

	await withStore(projectOf(values.project), (store) => moveTask(store, id, stage, workflowsPort));
}

/** `queue run`: drains one project, or every project, and prints one line for each run that started. */
async function queueRun(args: string[]): Promise<void> {
	const { values } = parse(args, 0, { project: STRING, all: BOOLEAN });
	const project = scopeOf(values.project, values.all);
	const started = project === undefined ? await drainAll(workflowsPort) : await drain(project, workflowsPort);

	for (const { project, taskId, runId } of started) console.log(`${project} ${taskId} ${runId}`);
}

/** The options and the positional arguments of `args`. An unknown option or more than `count` arguments is bad usage. */
function parse<T extends ParseArgsOptionsConfig>(args: string[], count: number, options: T) {
	try {
		const parsed = parseArgs({ args, options, strict: true, allowPositionals: true });
		const extra = parsed.positionals[count];

		if (extra !== undefined) throw new UsageError(`unexpected argument: ${extra}`);

		return parsed;
	} catch (cause) {
		if (Value.Check(ParseArgsError, cause)) throw new UsageError(cause.message);

		throw cause;
	}
}

/** The positional argument `value`, which the command needs. */
function required(value: string | undefined, name: string): string {
	if (value === undefined) throw new UsageError(`missing ${name}`);

	return value;
}

/** The port that `text` gives: an integer from 0 to 65535. */
function portOf(text: string): number {
	const port = Number(text);

	if (!/^\d+$/.test(text) || port > 65_535) {
		throw new UsageError(`--port: expected an integer from 0 to 65535: ${text}`);
	}

	return port;
}

/** The stage that `text` names. */
function stageOf(text: string): Stage {
	if (!Value.Check(Stage, text)) throw new UsageError(`unknown stage: ${text}, expected one of ${STAGES.join(", ")}`);

	return text;
}

/** The project of the agent shell, `HARNESS_PROJECT`. An empty value counts as unset. */
function agentProject(): string | undefined {
	return process.env[HARNESS_PROJECT] || undefined;
}

/** The project of a command: `--project`, else `HARNESS_PROJECT`, else `main`. */
function projectOf(option: string | undefined): string {
	return option ?? agentProject() ?? MAIN_PROJECT;
}

/** The project of a command that also takes `--all`, or `undefined` for every project. */
function scopeOf(option: string | undefined, all: boolean | undefined): string | undefined {
	if (all !== true) return projectOf(option);

	if (option !== undefined) throw new UsageError("--project and --all exclude each other");

	return undefined;
}

/** The text line of `task`: ID, project, stage, reason (or `-`) and title, with tabs between them. */
function taskLine(task: StateTask): string {
	// A tab or a line break in the title would break the fields or the lines.
	const title = task.title.replace(/[\t\r\n]/g, " ");

	return [task.id, task.project, task.stage, task.reason ?? "-", title].join("\t");
}

process.exitCode = await main(process.argv.slice(2));
