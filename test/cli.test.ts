import { spawnSync } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { HARNESS_PROJECT } from "@vzlentin/harness/protocol";
import { describe, expect, test } from "vitest";
import { parleyDir, writeParley } from "../src/parley/files.ts";
import { parleyOf, tempRoot, UUID, useTempState, writeProjects } from "./store/helpers.ts";

const CLI = fileURLToPath(new URL("../src/cli.ts", import.meta.url));

useTempState();

/** Runs `orda args` as a child process, in the temporary state, with no `HARNESS_PROJECT` but the one of `env`. */
function orda(args: string[], env: NodeJS.ProcessEnv = {}) {
	const { status, stdout, stderr } = spawnSync(process.execPath, [CLI, ...args], {
		env: { ...process.env, [HARNESS_PROJECT]: undefined, ...env },
		encoding: "utf8",
		timeout: 20_000,
	});

	return { status, stdout, stderr };
}

/** The ID that `orda task add` prints. */
function add(args: string[], env: NodeJS.ProcessEnv = {}): string {
	const { status, stdout, stderr } = orda(["task", "add", ...args], env);

	expect({ status, stderr }).toEqual({ status: 0, stderr: "" });
	expect(stdout).toMatch(/^[^\n]+\n$/);

	return stdout.trim();
}

/** The tasks that `orda task list --json` prints. */
function listJson(args: string[] = [], env: NodeJS.ProcessEnv = {}): unknown[] {
	const { status, stdout, stderr } = orda(["task", "list", "--json", ...args], env);

	expect({ status, stderr }).toEqual({ status: 0, stderr: "" });

	return JSON.parse(stdout);
}

function stateFolder(project = ""): string {
	return join(tempRoot(), "state", "harness", project);
}

describe("orda task", () => {
	test("add creates a todo task of main by the user, and list --json gives it with its project", () => {
		const id = add(["Fix the tab bar", "--body", "The tabs overlap."]);

		expect(id).toMatch(UUID);
		expect(listJson()).toEqual([
			{
				id,
				title: "Fix the tab bar",
				body: "The tabs overlap.",
				stage: "inbox",
				reason: "todo",
				parked: null,
				origin: "user",
				parleySlug: null,
				runId: null,
				runStatus: null,
				branch: null,
				head: null,
				createdAt: expect.any(Number),
				updatedAt: expect.any(Number),
				project: "main",
				parley: null,
				run: null,
				merge: null,
			},
		]);
	});

	test("with HARNESS_PROJECT, add creates the task in that project with the origin agent", () => {
		const id = add(["Fix the tab bar"], { [HARNESS_PROJECT]: "orda" });

		expect(listJson([], { [HARNESS_PROJECT]: "orda" })).toEqual([
			expect.objectContaining({ id, project: "orda", origin: "agent" }),
		]);
		expect(listJson(["--all"])).toEqual([expect.objectContaining({ id, project: "orda", origin: "agent" })]);
	});

	test("an empty HARNESS_PROJECT counts as unset", () => {
		const id = add(["Fix the tab bar"], { [HARNESS_PROJECT]: "" });

		expect(listJson()).toEqual([expect.objectContaining({ id, project: "main", origin: "user" })]);
	});

	test("move to backlog prints nothing, and list --stage backlog prints only that task as one text line", () => {
		const id = add(["Fix the tab bar"]);

		add(["Another task"]);

		expect(orda(["task", "move", id, "backlog"])).toEqual({ status: 0, stdout: "", stderr: "" });
		expect(orda(["task", "list", "--stage", "backlog"])).toEqual({
			status: 0,
			stdout: `${id}\tmain\tbacklog\t-\tFix the tab bar\n`,
			stderr: "",
		});
	});

	test("a tab or a line break in a title prints as a space in the text line", () => {
		const id = add(["Fix\tthe\ntab\r\nbar"]);

		expect(orda(["task", "list"]).stdout).toBe(`${id}\tmain\tinbox\ttodo\tFix the tab  bar\n`);
	});

	test("list shows the task of a parley file, and prints the warning of a bad file on stderr", () => {
		writeParley(parleyOf("orda-mobile"));

		const bad = join(parleyDir(), "bad.json");

		writeFileSync(bad, "{");

		const { status, stdout, stderr } = orda(["task", "list"]);

		expect(status).toBe(0);
		expect(stdout).toMatch(/^[0-9a-f-]{36}\tmain\tinbox\tparley\tThe orda-mobile parley\n$/);
		expect(stderr.startsWith(`${bad}: not valid JSON: `)).toBe(true);
		expect(stderr).toMatch(/^[^\n]+\n$/);
	});
});

describe("orda queue run", () => {
	test("with no ready task, it prints nothing, exits 0 and leaves the tasks as they are", () => {
		const id = add(["Fix the tab bar"]);

		expect(orda(["queue", "run"])).toEqual({ status: 0, stdout: "", stderr: "" });
		expect(orda(["queue", "run", "--all"])).toEqual({ status: 0, stdout: "", stderr: "" });
		expect(listJson()).toEqual([expect.objectContaining({ id, stage: "inbox", reason: "todo" })]);
	});
});

describe("the exit codes", () => {
	test.each([
		[[]],
		[["task"]],
		[["task", "nope"]],
		[["nope", "list"]],
		[["task", "list", "--nope"]],
		[["task", "list", "--project"]],
		[["task", "list", "--stage", "nope"]],
		[["task", "move", "x", "nope"]],
		[["task", "move", "x", "a\nb"]],
		[["task", "move", "x"]],
		[["task", "add"]],
		[["task", "add", "a", "b"]],
		[["task", "list", "--project", "orda", "--all"]],
		[["queue", "run", "--project", "orda", "--all"]],
	])("bad usage %j prints the reason and the usage, exits 2 and opens no store", (args) => {
		const { status, stdout, stderr } = orda(args);

		expect({ status, stdout }).toEqual({ status: 2, stdout: "" });
		expect(stderr).toMatch(/^orda: [^\n]+\nusage: orda task list /);
		expect(stderr).not.toContain("serve");
		expect(existsSync(stateFolder())).toBe(false);
	});

	test("an unknown task ID exits 4 with one line", () => {
		expect(orda(["task", "move", "nope", "backlog"])).toEqual({
			status: 4,
			stdout: "",
			stderr: 'orda: main: no task "nope"\n',
		});
	});

	test.each([
		[["task", "list", "--project", "nope"], {}],
		[["task", "add", "x", "--project", "nope"], {}],
		[["task", "move", "x", "backlog", "--project", "nope"], {}],
		[["queue", "run", "--project", "nope"], {}],
		[["task", "list"], { [HARNESS_PROJECT]: "nope" }],
	])("an unknown project in %j exits 4 with one line, and makes no folder", (args, env) => {
		expect(orda(args, env)).toEqual({ status: 4, stdout: "", stderr: 'orda: "nope": no such harness project\n' });
		expect(existsSync(stateFolder("nope"))).toBe(false);
	});

	test("another error, such as a bad projects.json, exits 1 with one line", () => {
		writeProjects(JSON.stringify({ "Bad\nName": join(tempRoot(), "repo") }));

		const { status, stdout, stderr } = orda(["task", "list"]);

		expect({ status, stdout }).toEqual({ status: 1, stdout: "" });
		expect(stderr).toMatch(/^orda: [^\n]+ has an invalid project: Bad Name\n$/);
	});

	test("a refused input exits 1 with the error of the store, and creates no task", () => {
		const { status, stdout, stderr } = orda(["task", "add", " "]);

		expect({ status, stdout }).toEqual({ status: 1, stdout: "" });
		expect(stderr).toMatch(/^orda: createTask: title: [^\n]+\n$/);
		expect(listJson()).toEqual([]);
	});
});
