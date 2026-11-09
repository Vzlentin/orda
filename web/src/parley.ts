/**
 * What the parley pane shows of a parley: one card for each decision, with its options, and the body and the path of
 * the answer route.
 */
import type { Parley } from "../../src/parley/check.ts";

/** An option button of a card: its key, its text, whether it is the plan, and whether it is the answer. */
export type CardOption = { key: string; text: string; plan: boolean; on: boolean };

/** The card of one decision: its heading, its tension, the label of an own answer, and its options. */
export type DecisionCard = {
	n: number;
	heading: string;
	tension: string | null;
	own: string | null;
	options: CardOption[];
};

/** The cards of the decisions of `parley`, in the order of the file. */
export function decisionCards(parley: Parley): DecisionCard[] {
	return parley.decisions.map((decision) => ({
		n: decision.n,
		heading: `${decision.n} · ${decision.title}`,
		tension: decision.tension ?? null,
		own: decision.answer === "own" ? (decision.label ?? null) : null,
		options: decision.options.map((option) => ({
			key: option.key,
			text: `${option.key} · ${option.label}`,
			plan: option.key === decision.plan,
			on: option.key === decision.answer,
		})),
	}));
}

/** The body of `POST /api/parleys/<slug>/answer`. */
export type AnswerBody = { answers: { n: number; answer: string }[] };

/** The body that answers the decision `n` with the option `key`. */
export function answerBody(n: number, key: string): AnswerBody {
	return { answers: [{ n, answer: key }] };
}

/** The path of the answer route of the parley `slug`. */
export function answerPath(slug: string): string {
	return `/api/parleys/${slug}/answer`;
}
