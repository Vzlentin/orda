/** The answers that the app gives to a parley, and the answer line that tells them to the agent. */
import { type Static, Type } from "typebox";
import { AnswerKey, assertParley, Decision, type Parley, ParleyRefused } from "./check.ts";
import { readParley, writeParley } from "./files.ts";

/** One answer to decision `n`: a pick of an option key, or `own` with a label and the user's words. */
export const Answer = Type.Object(
	{
		n: Decision.properties.n,
		answer: AnswerKey,
		label: Decision.properties.label,
		words: Decision.properties.words,
	},
	{ additionalProperties: false },
);

/** One answer to decision `n`. */
export type Answer = Static<typeof Answer>;

/**
 * Applies `answers` to the parley of `slug`, writes the file and returns the new parley. Each update replaces the
 * answer of decision `n` as one unit: a label or words that it does not give go. It never changes `status` or
 * `design_sense`. A bad slug, an unknown `n`, an `n` given twice or a result that does not pass the check throws
 * `ParleyRefused`, on one line that starts with the slug, and the file does not change. A missing file throws
 * `ParleyNotFound`, and a bad file throws its own error.
 */
export function answerParley(slug: string, answers: Answer[]): Parley {
	const next = readParley(slug);
	const updated = new Set<number>();

	for (const [index, update] of answers.entries()) {
		const at = `${slug}: answers[${index}].n`;
		const decision = next.decisions.find((candidate) => candidate.n === update.n);

		if (decision === undefined) {
			const numbers = next.decisions.map((candidate) => candidate.n).toSorted((a, b) => a - b);

			throw new ParleyRefused(`${at}: expected the number of a decision (${numbers.join(", ")})`);
		}

		if (updated.has(update.n))
			throw new ParleyRefused(`${at}: expected a number that no other update has, ${update.n} is taken`);

		updated.add(update.n);
		decision.answer = update.answer;

		if (update.label === undefined) delete decision.label;
		else decision.label = update.label;

		if (update.words === undefined) delete decision.words;
		else decision.words = update.words;
	}

	// The file passed the check when it was read, so only the answers can fail it now.
	try {
		assertParley(next, slug, slug);
	} catch (cause) {
		if (!(cause instanceof Error)) throw cause;

		throw new ParleyRefused(cause.message, { cause });
	}

	writeParley(next);

	return next;
}

/**
 * The line that gives `answers` to the agent: `[<slug>]`, then one part for each answer, in their order. A pick is
 * `<n><key>`. An own answer is `<n>:` and the JSON string of its words joined with one space, or of its label when it
 * has no words.
 */
export function answerLine(slug: string, answers: Answer[]): string {
	const parts = answers.map((update) =>
		update.answer === "own"
			? `${update.n}:${JSON.stringify(update.words?.join(" ") ?? update.label)}`
			: `${update.n}${update.answer}`,
	);

	return [`[${slug}]`, ...parts].join(" ");
}
