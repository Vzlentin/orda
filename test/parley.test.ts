import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, test, vi } from "vite-plus/test";
import { type Answer, answerLine, answerParley } from "../src/parley/answers.ts";
import type { Decision, Parley } from "../src/parley/check.ts";
import { listParleys, ParleyNotFound, parleyDir, readParley, writeParley } from "../src/parley/files.ts";

// An open parley with a your call, a my call and an own answer with a label and words.
const OPEN: Parley = {
	slug: "orda-mobile",
	status: "open",
	title: "Orda on the phone",
	goal: "Use the queue from the phone.",
	evidence: ["the mock has a tab bar"],
	design_sense: "one pane at a time",
	decisions: [
		{
			n: 1,
			title: "First tab",
			kind: "your call",
			options: [
				{ key: "a", label: "the inbox", gains: ["the queue comes first"] },
				{ key: "b", label: "the agent" },
			],
			plan: "a",
		},
		{
			n: 2,
			title: "Park gesture",
			kind: "my call",
			tension: "speed or safety",
			options: [
				{ key: "a", label: "a swipe" },
				{ key: "b", label: "a button", costs: ["one more tap"] },
			],
			plan: "b",
		},
		{
			n: 3,
			title: "Reason badges",
			kind: "your call",
			options: [
				{ key: "a", label: "text" },
				{ key: "b", label: "dots" },
			],
			plan: "a",
			answer: "own",
			label: "text and color",
			words: ["keep the `text`, add **color**"],
		},
	],
};

let home: string;
let state: string;

beforeEach(() => {
	home = mkdtempSync(join(tmpdir(), "orda-parley-"));
	state = join(home, "state");
	vi.stubEnv("HOME", home);
	vi.stubEnv("XDG_STATE_HOME", state);
});

afterEach(() => {
	vi.unstubAllEnvs();
	rmSync(home, { recursive: true, force: true });
});

function fileOf(slug: string): string {
	return join(state, "parley", `${slug}.json`);
}

/** Writes `text` as the file of `slug`, with no check, and gives its path. */
function writeRaw(slug: string, text: string): string {
	const path = fileOf(slug);

	mkdirSync(join(state, "parley"), { recursive: true });
	writeFileSync(path, text);

	return path;
}

function item<T>(list: T[], index: number): T {
	const value = list[index];

	if (value === undefined) throw new Error(`no item ${index}`);

	return value;
}

function decisionOf(data: Parley, index: number): Decision {
	return item(data.decisions, index);
}

/** The message of the error that `run` throws, after a check that it is one line. */
function errorLine(run: () => void): string {
	try {
		run();
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		expect(cause.message).not.toMatch(/\n/);

		return cause.message;
	}

	throw new Error("expected an error");
}

/** Reading `text` as the file of `slug` fails with one line that starts with the path and `at`. Gives the line. */
function rejectsText(text: string, at: string, slug = OPEN.slug): string {
	const path = writeRaw(slug, text);
	const message = errorLine(() => readParley(slug));

	expect(message.startsWith(`${path}: ${at}: `), message).toBe(true);

	return message;
}

/**
 * The fixture with one change fails to read, and the error names the file and the JSON path of the bad value. Gives
 * the line.
 */
function rejects(change: (data: Parley) => void, at: string): string {
	const data = structuredClone(OPEN);

	change(data);

	return rejectsText(JSON.stringify(data), at);
}

/** The fixture with one change fails to read with the full line `<path>: <at>: <text>`. */
function rejectsWith(change: (data: Parley) => void, at: string, text: string): void {
	expect(rejects(change, at)).toBe(`${fileOf(OPEN.slug)}: ${at}: ${text}`);
}

/** A change of the fixture that makes the value at `at` bad, and the text that its error line ends with. */
interface FieldText {
	at: string;
	change: (data: Parley) => void;
	text: string;
}

const PLAIN_TEXT = "expected plain text, with no backtick and no **";
const LIST_TEXT = "expected a list that is not empty";
const OBJECT_TEXT = "expected an object";

const FIELD_TEXTS: FieldText[] = [
	{ at: "decisions[1].title", change: (data) => (decisionOf(data, 1).title = "a`b"), text: PLAIN_TEXT },
	{ at: "slug", change: (data) => (data.slug = "a`b"), text: PLAIN_TEXT },
	{ at: "slug", change: (data) => (data.slug = "Orda-Mobile"), text: "expected lowercase words with hyphens" },
	{ at: "evidence", change: (data) => (data.evidence = []), text: LIST_TEXT },
	{ at: "decisions[0].options", change: (data) => (decisionOf(data, 0).options = []), text: LIST_TEXT },
	{ at: "decisions", change: (data) => (data.decisions = []), text: LIST_TEXT },
	{ at: "decisions[2].words", change: (data) => (decisionOf(data, 2).words = []), text: LIST_TEXT },
	{ at: "decisions[0]", change: (data) => Object.assign(data.decisions, [0]), text: OBJECT_TEXT },
	{
		at: "decisions[0].options[0]",
		change: (data) => Object.assign(decisionOf(data, 0).options, [null]),
		text: OBJECT_TEXT,
	},
	{
		at: "decisions[0].kind",
		change: (data) => Object.assign(decisionOf(data, 0), { kind: "their call" }),
		text: 'expected "your call" or "my call"',
	},
	{
		at: "decisions[0].answer",
		change: (data) => Object.assign(decisionOf(data, 0), { answer: 0 }),
		text: "expected own or a key of its options",
	},
];

describe("readParley", () => {
	test("a valid file reads as it is", () => {
		writeRaw(OPEN.slug, JSON.stringify(OPEN, null, 2));
		expect(readParley(OPEN.slug)).toEqual(OPEN);
	});

	test("a bad slug fails with the slug error, and no file is read or created", () => {
		// A valid file at the path that ../x would give.
		mkdirSync(state, { recursive: true });
		writeFileSync(join(state, "x.json"), JSON.stringify({ ...OPEN, slug: "x" }));
		writeRaw("bad", JSON.stringify({ ...OPEN, slug: "bad" }));
		expect(errorLine(() => readParley("../x"))).toBe('"../x": expected lowercase words with hyphens');
		expect(errorLine(() => readParley("Bad"))).toBe('"Bad": expected lowercase words with hyphens');
		expect(errorLine(() => readParley(""))).toBe('"": expected lowercase words with hyphens');
	});

	test("a missing file throws ParleyNotFound with the slug and the path", () => {
		let error: unknown;

		try {
			readParley("missing");
		} catch (cause) {
			error = cause;
		}

		expect(error).toBeInstanceOf(ParleyNotFound);
		expect(error).toMatchObject({ slug: "missing", path: fileOf("missing") });
	});

	test("a file that is not JSON fails with one line", () => {
		const path = writeRaw("broken", '{\n  "slug": "broken",\n  "status": \n}\n');

		expect(errorLine(() => readParley("broken")).startsWith(`${path}: not valid JSON: `)).toBe(true);
	});

	test("a value that is not an object fails", () => {
		const path = writeRaw(OPEN.slug, "[]");

		expect(errorLine(() => readParley(OPEN.slug))).toBe(`${path}: expected a JSON object`);
	});
});

describe("the schema rules", () => {
	test("an unknown key fails at every level", () => {
		rejects((data) => Object.assign(data, { owner: "me" }), "owner");
		rejects((data) => Object.assign(decisionOf(data, 1), { owner: "me" }), "decisions[1].owner");
		rejects(
			(data) => Object.assign(item(decisionOf(data, 0).options, 1), { owner: "me" }),
			"decisions[0].options[1].owner",
		);

		const message = errorLine(() => readParley(OPEN.slug));

		expect(message).toMatch(/: unknown key, expected one of key, label, gains, costs$/);
	});

	test("a missing key fails", () => {
		rejectsText(JSON.stringify({ ...OPEN, goal: undefined }), "goal");
		rejects((data) => Object.assign(decisionOf(data, 0), { plan: undefined }), "decisions[0].plan");
	});

	test("an empty string fails, and a string with only white space is empty", () => {
		rejects((data) => (data.title = ""), "title");
		rejects((data) => (data.goal = " \t\n"), "goal");
		rejects((data) => (decisionOf(data, 2).words = [" "]), "decisions[2].words[0]");
	});

	test("an empty list fails", () => {
		rejects((data) => (data.decisions = []), "decisions");
		rejects((data) => (data.evidence = []), "evidence");
		rejects((data) => (decisionOf(data, 0).options = []), "decisions[0].options");
		rejects((data) => (decisionOf(data, 2).words = []), "decisions[2].words");
	});

	test("a backtick or ** fails in text, but not in words", () => {
		rejects((data) => (decisionOf(data, 1).title = "What `w-*` widgets are for"), "decisions[1].title");
		rejects((data) => (item(decisionOf(data, 0).options, 0).label = "the **inbox**"), "decisions[0].options[0].label");

		// The words of decision 3 have a backtick and **.
		writeRaw(OPEN.slug, JSON.stringify(OPEN));
		expect(readParley(OPEN.slug)).toEqual(OPEN);
	});

	test("a slug that is not the file name fails", () => {
		rejectsText(JSON.stringify(OPEN), "slug", "other-name");
	});

	test("a status that is not open or contract fails", () => {
		rejects((data) => Object.assign(data, { status: "closed" }), "status");
		expect(errorLine(() => readParley(OPEN.slug))).toMatch(/: status: expected "open" or "contract"$/);
	});

	test("a contract with no design_sense fails", () => {
		rejects((data) => {
			data.status = "contract";
			delete data.design_sense;

			for (const decision of data.decisions) decision.answer ??= decision.plan;
		}, "design_sense");
	});

	test("a contract with an unanswered decision fails", () => {
		rejects((data) => {
			data.status = "contract";
			decisionOf(data, 1).answer = "a";
		}, "decisions[0].answer");
	});

	test("a kind that is not your call or my call fails", () => {
		rejects((data) => Object.assign(decisionOf(data, 0), { kind: "their call" }), "decisions[0].kind");
	});

	test("an n that is not a positive integer fails", () => {
		rejects((data) => (decisionOf(data, 0).n = 0), "decisions[0].n");
		rejects((data) => (decisionOf(data, 0).n = 1.5), "decisions[0].n");
		rejects((data) => Object.assign(decisionOf(data, 0), { n: "1" }), "decisions[0].n");
	});

	test("a duplicate n fails at the later decision", () => {
		rejects((data) => (decisionOf(data, 2).n = 1), "decisions[2].n");
	});

	test("an option key that is not one lowercase letter fails", () => {
		rejects((data) => (item(decisionOf(data, 0).options, 0).key = "A"), "decisions[0].options[0].key");
		rejects((data) => (item(decisionOf(data, 0).options, 0).key = "ab"), "decisions[0].options[0].key");
	});

	test("a duplicate option key fails at the later option", () => {
		rejects((data) => (item(decisionOf(data, 0).options, 1).key = "a"), "decisions[0].options[1].key");
	});

	test("a plan that is not an option key fails", () => {
		rejects((data) => (decisionOf(data, 0).plan = "z"), "decisions[0].plan");
	});

	test("an answer that is not own or an option key fails", () => {
		rejects((data) => (decisionOf(data, 0).answer = "z"), "decisions[0].answer");
	});

	test("an own answer with no label fails", () => {
		rejects((data) => delete decisionOf(data, 2).label, "decisions[2].label");
	});
});

describe("the error text of each field", () => {
	test.each(FIELD_TEXTS)("a bad $at gives $text", ({ at, change, text }) => rejectsWith(change, at, text));

	test("an option key that is not a string expects one lowercase letter", () => {
		rejectsWith(
			(data) => Object.assign(item(decisionOf(data, 0).options, 0), { key: 0 }),
			"decisions[0].options[0].key",
			"expected one lowercase letter",
		);
	});

	test("a plan that is not a string expects a key of its options", () => {
		rejectsWith(
			(data) => Object.assign(decisionOf(data, 0), { plan: 0 }),
			"decisions[0].plan",
			"expected a key of its options",
		);
	});

	test("a plan that is not a lowercase letter expects a key of its options, with the keys", () => {
		rejectsWith(
			(data) => (decisionOf(data, 0).plan = "A"),
			"decisions[0].plan",
			"expected a key of its options (a, b)",
		);
	});

	test("a slug that is not a string expects a string that is not empty", () => {
		rejectsWith((data) => Object.assign(data, { slug: null }), "slug", "expected a string that is not empty");
	});

	test("an n of the wrong type and an n below 1 expect a positive integer", () => {
		rejectsWith(
			(data) => Object.assign(decisionOf(data, 0), { n: "1" }),
			"decisions[0].n",
			"expected a positive integer",
		);
		rejectsWith((data) => (decisionOf(data, 0).n = 0), "decisions[0].n", "expected a positive integer");
	});
});

describe("listParleys", () => {
	test("a missing folder gives no parley and no warning", () => {
		expect(listParleys()).toEqual({ parleys: [], warnings: [] });
	});

	test("a file that is not JSON and a file that breaks the schema are skipped with one warning each", () => {
		writeRaw(OPEN.slug, JSON.stringify(OPEN));

		const broken = writeRaw("broken", "{");
		const bad = writeRaw("bad", JSON.stringify({ ...OPEN, slug: "bad", title: "" }));

		writeFileSync(join(state, "parley", "notes.txt"), "not a parley");

		const list = listParleys();

		expect(list.parleys).toEqual([OPEN]);
		expect(list.warnings).toHaveLength(2);
		expect(list.warnings[0]).toBe(`${bad}: title: expected a string that is not empty`);
		expect(list.warnings[1]?.startsWith(`${broken}: not valid JSON: `)).toBe(true);
	});

	test("the parleys come in the order of their slugs, not of their file names", () => {
		for (const slug of ["b", "a-b", "a"]) writeParley({ ...OPEN, slug });

		expect(listParleys().parleys.map((parley) => parley.slug)).toEqual(["a", "a-b", "b"]);
	});

	test("the folder is ~/.local/state/parley when XDG_STATE_HOME is empty or unset", () => {
		const fallback = join(home, ".local/state/parley");

		mkdirSync(fallback, { recursive: true });
		writeFileSync(join(fallback, `${OPEN.slug}.json`), JSON.stringify(OPEN));
		expect(parleyDir()).toBe(join(state, "parley"));
		expect(listParleys().parleys).toEqual([]);

		vi.stubEnv("XDG_STATE_HOME", "");
		expect(parleyDir()).toBe(fallback);
		expect(listParleys().parleys).toEqual([OPEN]);

		vi.stubEnv("XDG_STATE_HOME", undefined);
		expect(parleyDir()).toBe(fallback);
		expect(readParley(OPEN.slug)).toEqual(OPEN);
	});
});

describe("writeParley", () => {
	test("a written file uses tabs, ends with a newline and reads back equal", () => {
		writeParley(OPEN);

		const text = readFileSync(fileOf(OPEN.slug), "utf8");

		expect(text.startsWith('{\n\t"slug": "orda-mobile",\n\t"status": "open",\n')).toBe(true);
		expect(text.endsWith("}\n")).toBe(true);
		expect(readParley(OPEN.slug)).toEqual(OPEN);
	});

	test("bad data throws one line with the path, and the file does not change", () => {
		writeParley(OPEN);

		const path = fileOf(OPEN.slug);
		const before = readFileSync(path, "utf8");
		const data = structuredClone(OPEN);

		decisionOf(data, 0).plan = "z";
		expect(errorLine(() => writeParley(data)).startsWith(`${path}: decisions[0].plan: `)).toBe(true);
		expect(readFileSync(path, "utf8")).toBe(before);
	});

	test("a bad slug throws the slug error, and no file and no folder are created", () => {
		expect(errorLine(() => writeParley({ ...OPEN, slug: "../x" }))).toBe(
			'"../x": expected lowercase words with hyphens',
		);
		expect(errorLine(() => writeParley({ ...OPEN, slug: "Bad" }))).toBe('"Bad": expected lowercase words with hyphens');
		expect(existsSync(join(state, "x.json"))).toBe(false);
		expect(existsSync(join(state, "parley"))).toBe(false);
	});
});

describe("answerParley", () => {
	beforeEach(() => writeParley(OPEN));

	test("a pick sets the answer, and an own answer sets its label and words", () => {
		const next = answerParley(OPEN.slug, [
			{ n: 1, answer: "b" },
			{ n: 2, answer: "own", label: "a long press", words: ['a "long press", not a `swipe`'] },
		]);

		expect(next.decisions).toStrictEqual([
			{ ...decisionOf(OPEN, 0), answer: "b" },
			{ ...decisionOf(OPEN, 1), answer: "own", label: "a long press", words: ['a "long press", not a `swipe`'] },
			decisionOf(OPEN, 2),
		]);
		expect(readParley(OPEN.slug)).toEqual(next);
	});

	test("a pick on an earlier own answer removes its label and words", () => {
		const next = answerParley(OPEN.slug, [{ n: 3, answer: "b" }]);
		const expected = structuredClone(decisionOf(OPEN, 2));

		delete expected.label;
		delete expected.words;
		expected.answer = "b";
		expect(decisionOf(next, 2)).toStrictEqual(expected);
		expect(readParley(OPEN.slug)).toEqual(next);
	});

	test("an unknown n, a duplicate n and a bad result are refused, and the file does not change", () => {
		const path = fileOf(OPEN.slug);
		const before = readFileSync(path, "utf8");

		const refused: [Answer[], string][] = [
			[[{ n: 9, answer: "a" }], "orda-mobile: answers[0].n: expected the number of a decision (1, 2, 3)"],
			[
				[
					{ n: 1, answer: "a" },
					{ n: 1, answer: "b" },
				],
				"orda-mobile: answers[1].n: expected a number that no other update has, 1 is taken",
			],
			[[{ n: 1, answer: "z" }], "orda-mobile: decisions[0].answer: expected own or a key of its options (a, b)"],
			[[{ n: 1, answer: "own" }], "orda-mobile: decisions[0].label: expected a label, as the answer is own"],
		];

		for (const [answers, line] of refused) {
			expect(errorLine(() => answerParley(OPEN.slug, answers))).toBe(line);
			expect(readFileSync(path, "utf8")).toBe(before);
		}
	});

	test("status and design_sense do not change when every decision has an answer", () => {
		const next = answerParley(OPEN.slug, [
			{ n: 1, answer: "a" },
			{ n: 2, answer: "b" },
		]);

		expect(next.status).toBe("open");
		expect(next.design_sense).toBe("one pane at a time");

		const plain = structuredClone(OPEN);

		delete plain.design_sense;
		writeParley(plain);

		const answered = answerParley(OPEN.slug, [
			{ n: 1, answer: "a" },
			{ n: 2, answer: "b" },
		]);

		expect(answered.status).toBe("open");
		expect(Object.hasOwn(answered, "design_sense")).toBe(false);
		expect(readParley(OPEN.slug)).toEqual(answered);
	});

	test("a bad slug and a missing parley are refused", () => {
		expect(errorLine(() => answerParley("../x", [{ n: 1, answer: "a" }]))).toBe(
			'"../x": expected lowercase words with hyphens',
		);
		expect(() => answerParley("missing", [{ n: 1, answer: "a" }])).toThrow(ParleyNotFound);
	});
});

describe("answerLine", () => {
	test("a pick is the number and the key, in the order of the answers", () => {
		expect(
			answerLine("orda-mobile", [
				{ n: 3, answer: "b" },
				{ n: 1, answer: "a", words: ["a is fine"] },
			]),
		).toBe("[orda-mobile] 3b 1a");
	});

	test("an own answer is the JSON string of its words joined with one space", () => {
		expect(
			answerLine("orda-mobile", [
				{ n: 1, answer: "a" },
				{ n: 3, answer: "own", label: "inbox first", words: ["keep the inbox", "first"] },
			]),
		).toBe('[orda-mobile] 1a 3:"keep the inbox first"');
	});

	test("an own answer with no words is the JSON string of its label", () => {
		expect(answerLine("orda-mobile", [{ n: 2, answer: "own", label: "a long press" }])).toBe(
			'[orda-mobile] 2:"a long press"',
		);
	});

	test("a double quote in the words is escaped", () => {
		expect(answerLine("orda-mobile", [{ n: 2, answer: "own", label: "x", words: ['say "park"'] }])).toBe(
			'[orda-mobile] 2:"say \\"park\\""',
		);
	});
});
