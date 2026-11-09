/**
 * The schema of a parley file, with the rules of `skills/parley/decisions.mjs`. Each schema node keeps, in its
 * `expected` key, the text that `decisions.mjs` gives for a bad value of its field, so that the agent and the app report
 * a bad file in the same way. Two cases differ: when a value has more than one error, the first error can be another
 * one, and a `plan` or `answer` that is not a string does not list the option keys.
 */
import { type Static, type TSchema, Type } from "typebox";
import type { TLocalizedValidationError } from "typebox/error";
import { Value } from "typebox/value";

const LIST_TEXT = "expected a list that is not empty";
const OBJECT_TEXT = "expected an object";
const SLUG_TEXT = "expected lowercase words with hyphens";
const PLAN_TEXT = "expected a key of its options";
const ANSWER_TEXT = "expected own or a key of its options";

/** A schema node with the text of what its value is expected to be. */
const Expected = Type.Object({ expected: Type.String() });

const NotBlank = Type.String({ pattern: "\\S", expected: "expected a string that is not empty" });

const Plain = Type.String({
	pattern: "^(?![\\s\\S]*(`|\\*\\*))",
	expected: "expected plain text, with no backtick and no **",
});

const Text = Type.Intersect([NotBlank, Plain]);
const Texts = Type.Array(Text, { minItems: 1, expected: LIST_TEXT });
const Key = Type.String({ pattern: "^[a-z]$", expected: "expected one lowercase letter" });

// The slug pattern also refuses a blank string and a backtick: NotBlank and Plain come first only to give the first
// error of decisions.mjs.
const Slug = Type.Intersect([
	NotBlank,
	Plain,
	Type.String({ pattern: "^[a-z0-9]+(-[a-z0-9]+)*$", expected: SLUG_TEXT }),
]);

/** The answer to a decision: `own` or an option key. The rules check which key. */
export const AnswerKey = Type.String({ expected: ANSWER_TEXT });

const Option = Type.Object(
	{ key: Key, label: Text, gains: Type.Optional(Texts), costs: Type.Optional(Texts) },
	{ additionalProperties: false, expected: OBJECT_TEXT },
);

/** One decision of a parley. `answer` is `own` or an option key; `words` are the user's exact words. */
export const Decision = Type.Object(
	{
		n: Type.Integer({ minimum: 1, expected: "expected a positive integer" }),
		title: Text,
		kind: Type.Enum(["your call", "my call"], { expected: 'expected "your call" or "my call"' }),
		options: Type.Array(Option, { minItems: 1, expected: LIST_TEXT }),
		// The rules check that the plan is an option key, and give the keys in the error.
		plan: Type.String({ expected: PLAN_TEXT }),
		tension: Type.Optional(Text),
		answer: Type.Optional(AnswerKey),
		label: Type.Optional(Text),
		// The exact words can quote code or Markdown.
		words: Type.Optional(Type.Array(NotBlank, { minItems: 1, expected: LIST_TEXT })),
	},
	{ additionalProperties: false, expected: OBJECT_TEXT },
);

/** One decision of a parley. */
export type Decision = Static<typeof Decision>;

/** A parley file, `<slug>.json`. A contract has `design_sense` and an answer on each decision. */
export const Parley = Type.Object(
	{
		slug: Slug,
		status: Type.Enum(["open", "contract"], { expected: 'expected "open" or "contract"' }),
		title: Text,
		goal: Text,
		decisions: Type.Array(Decision, { minItems: 1, expected: LIST_TEXT }),
		evidence: Type.Optional(Texts),
		design_sense: Type.Optional(Text),
	},
	{ additionalProperties: false, expected: "expected a JSON object" },
);

/** A parley file, `<slug>.json`. */
export type Parley = Static<typeof Parley>;

/**
 * The parley refuses a slug or answers that the caller gave, such as a bad slug or an answer to an unknown decision, so
 * that a route can give 400.
 */
export class ParleyRefused extends Error {
	constructor(message: string, options?: ErrorOptions) {
		super(message, options);
		this.name = "ParleyRefused";
	}
}

/**
 * Throws `ParleyRefused`, on one line, when `slug` is not lowercase words with hyphens. Call it before a path is built
 * from a slug.
 */
export function assertSlug(slug: string): void {
	if (!Value.Check(Slug, slug)) throw new ParleyRefused(`${JSON.stringify(slug)}: ${SLUG_TEXT}`);
}

/**
 * Checks that `value` is the parley of the file `<name>.json`. A bad value throws one Error, on one line: `where` (a
 * file or a slug), the JSON path of the bad value and what is expected.
 */
export function assertParley(value: unknown, where: string, name: string): asserts value is Parley {
	if (!Value.Check(Parley, value)) throw new Error(`${where}: ${schemaError(Parley, Value.Errors(Parley, value))}`);

	const error = ruleError(value, name);

	if (error !== undefined) throw new Error(`${where}: ${error}`);
}

/**
 * The first error of `errors`, the errors of a value against `schema`: the JSON path of the bad value and the
 * `expected` text of the schema node that failed, or the TypeBox message when the node has none. An unknown key and a
 * missing key have their own text. An unknown key gives a `boolean` error at its own path before the
 * `additionalProperties` error that names it, so the `boolean` errors do not count.
 */
export function schemaError(schema: TSchema, errors: TLocalizedValidationError[]): string {
	const error = errors.find((candidate) => candidate.keyword !== "boolean");

	if (error === undefined) return "expected a valid value";

	const at = jsonPath(error.instancePath);
	const node = Value.Pointer.Get(schema, error.schemaPath.slice(1));

	if (error.keyword === "additionalProperties") {
		const [key = ""] = error.params.additionalProperties;
		const keys = Type.IsObject(node) ? Object.keys(node.properties) : [];

		return `${child(at, key)}: unknown key, expected one of ${keys.join(", ")}`;
	}

	if (error.keyword === "required") {
		const [key = ""] = error.params.requiredProperties;

		return `${child(at, key)}: missing, expected a value`;
	}

	const text = Value.Check(Expected, node) ? node.expected : error.message;

	return at === "" ? text : `${at}: ${text}`;
}

/** The rules that a schema cannot express, in the order of `decisions.mjs`. */
function ruleError(parley: Parley, name: string): string | undefined {
	if (parley.slug !== name) return `slug: expected ${name}, the file name without .json`;

	if (parley.status === "contract" && parley.design_sense === undefined) {
		return "design_sense: expected a string, as the status is contract";
	}

	const numbers = new Set<number>();

	for (const [index, decision] of parley.decisions.entries()) {
		const at = `decisions[${index}]`;
		const error = decisionError(decision, at, parley.status);

		if (error !== undefined) return error;

		if (numbers.has(decision.n)) return `${at}.n: expected a number that no other decision has, ${decision.n} is taken`;

		numbers.add(decision.n);
	}

	return undefined;
}

function decisionError(decision: Decision, at: string, status: Parley["status"]): string | undefined {
	const keys: string[] = [];

	for (const [index, option] of decision.options.entries()) {
		if (keys.includes(option.key)) {
			return `${at}.options[${index}].key: expected a key that no other option has, ${option.key} is taken`;
		}

		keys.push(option.key);
	}

	const choices = `(${keys.join(", ")})`;

	if (!keys.includes(decision.plan)) return `${at}.plan: ${PLAN_TEXT} ${choices}`;

	if (decision.answer === undefined && status === "contract") {
		return `${at}.answer: expected an answer, as the status is contract`;
	}

	if (decision.answer !== undefined && decision.answer !== "own" && !keys.includes(decision.answer)) {
		return `${at}.answer: ${ANSWER_TEXT} ${choices}`;
	}

	if (decision.answer === "own" && decision.label === undefined) {
		return `${at}.label: expected a label, as the answer is own`;
	}

	return undefined;
}

/** The JSON path of a JSON pointer, as `decisions.mjs` writes it: `/decisions/0/plan` is `decisions[0].plan`. */
function jsonPath(pointer: string): string {
	let path = "";

	for (const segment of pointer.split("/").slice(1))
		path = /^\d+$/.test(segment) ? `${path}[${segment}]` : child(path, segment);

	return path;
}

function child(at: string, key: string): string {
	return at === "" ? key : `${at}.${key}`;
}
