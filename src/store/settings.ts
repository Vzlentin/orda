/**
 * The settings of a project. Each key is one row of the `settings` table, with its JSON value in `value_json`. A key
 * with no row has its default value.
 */
import { type Static, Type } from "typebox";
import { Value } from "typebox/value";
import { schemaError } from "../parley/check.ts";
import { type Store, writeTransaction } from "./database.ts";

/** `autoDrain` starts the run of a task that moves to ready. `inboxDecayDays = 0` turns decay off. */
export const Settings = Type.Object(
	{ autoDrain: Type.Boolean(), inboxDecayDays: Type.Integer({ minimum: 0, maximum: 365 }) },
	{ additionalProperties: false },
);

export type Settings = Static<typeof Settings>;

// `Type.Partial` drops `additionalProperties: false`, so it is given again.
export const SettingsChange = Type.Partial(Settings, { additionalProperties: false });

export type SettingsChange = Static<typeof SettingsChange>;

export const DEFAULT_SETTINGS = { autoDrain: false, inboxDecayDays: 7 } satisfies Settings;

const Row = Type.Object({ key: Type.String(), value_json: Type.String() });

/** The settings of the project. A stored value that is not valid JSON or does not pass the check throws one line. */
export function getSettings(store: Store): Settings {
	const stored = new Map<string, unknown>();

	for (const row of store.db.prepare("SELECT key, value_json FROM settings ORDER BY key").all()) {
		if (!Value.Check(Row, row)) throw new Error(`${store.path}: settings: ${schemaError(Row, Value.Errors(Row, row))}`);

		try {
			stored.set(row.key, JSON.parse(row.value_json));
		} catch (cause) {
			if (!(cause instanceof SyntaxError)) throw cause;

			throw new Error(`${store.path}: settings: ${row.key}: not valid JSON: ${cause.message.replace(/\s+/g, " ")}`);
		}
	}

	const settings = { ...DEFAULT_SETTINGS, ...Object.fromEntries(stored) };

	if (!Value.Check(Settings, settings)) {
		throw new Error(`${store.path}: settings: ${schemaError(Settings, Value.Errors(Settings, settings))}`);
	}

	return settings;
}

/**
 * Checks `change`, writes each key whose value differs from the current value, and gives the settings. A change that
 * changes nothing writes nothing.
 */
export function setSettings(store: Store, change: SettingsChange): Settings {
	if (!Value.Check(SettingsChange, change)) {
		throw new Error(`setSettings: ${schemaError(SettingsChange, Value.Errors(SettingsChange, change))}`);
	}

	return writeTransaction(store.db, () => {
		const current = new Map<string, unknown>(Object.entries(getSettings(store)));

		const upsert = store.db.prepare(
			"INSERT INTO settings (key, value_json) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json",
		);

		for (const [key, value] of Object.entries(change)) {
			if (value !== current.get(key)) upsert.run(key, JSON.stringify(value));
		}

		return getSettings(store);
	});
}
