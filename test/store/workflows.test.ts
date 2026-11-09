import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, test } from "vite-plus/test";
import { Conflict } from "../../src/store/database.ts";
import { checkRunCommand, RunNotFound, workflowsPort } from "../../src/store/workflows.ts";
import { errorOf, rejectionOf, tempRoot, useTempState } from "./helpers.ts";

useTempState();

const RUN_ID = "20261109T003123-8118c46d";

/** The runs directory of workflows in the temporary state. */
function runsDir(): string {
	return join(tempRoot(), "state", "workflows", "runs");
}

describe("the run view of the real port", () => {
	test("a run with no run directory is not found", async () => {
		const error = await rejectionOf(workflowsPort.runView(RUN_ID));

		expect(error).toBeInstanceOf(RunNotFound);
		expect(error.message).toBe(`no run ${RUN_ID} in ${runsDir()}`);
	});

	test("a run whose project has no host store is not found, and no host store appears", async () => {
		mkdirSync(join(runsDir(), RUN_ID), { recursive: true });
		writeFileSync(join(runsDir(), RUN_ID, "project"), "orda\n");

		const error = await rejectionOf(workflowsPort.runView(RUN_ID));

		expect(error).toBeInstanceOf(RunNotFound);
		expect(error.message).toBe(`run ${RUN_ID} has no workflow`);
		expect(existsSync(join(tempRoot(), "state", "harness", "orda", "durable.sqlite"))).toBe(false);
	});
});

describe("checkRunCommand", () => {
	const STOP = ["stop", RUN_ID];
	const RESUME = ["resume", RUN_ID, "--background"];

	test("exit 0 succeeds", () => {
		expect(checkRunCommand(STOP, { code: 0, stdout: [], stderr: [] })).toBeUndefined();
	});

	test.each([
		[
			"exit 4, a gone run, throws RunNotFound",
			RunNotFound,
			STOP,
			4,
			[`workflows: no run ${RUN_ID} in /runs`],
			`workflows: no run ${RUN_ID} in /runs`,
		],
		[
			"exit 1 throws Conflict",
			Conflict,
			STOP,
			1,
			[`workflows: run ${RUN_ID} is not running`],
			`workflows: run ${RUN_ID} is not running`,
		],
		[
			"exit 2 throws Conflict",
			Conflict,
			RESUME,
			2,
			[`workflows: run ${RUN_ID} does not wait for an answer`, "usage: workflows resume <run-id>"],
			`workflows: run ${RUN_ID} does not wait for an answer usage: workflows resume <run-id>`,
		],
		[
			"exit 3 with no stderr throws Conflict",
			Conflict,
			RESUME,
			3,
			[],
			`workflows resume ${RUN_ID} --background exited with 3`,
		],
	])("%s, with its error text on one line", (_, type, args, code, stderr, message) => {
		const error = errorOf(() => checkRunCommand(args, { code, stdout: [], stderr }));

		expect(error).toBeInstanceOf(type);
		expect(error.message).toBe(message);
	});
});
