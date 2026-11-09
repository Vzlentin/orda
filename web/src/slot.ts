/** A resource that stays open while its key stays the same. */
export type Keyed<T> = { key: string; value: T };

/** The resource that a drawing wants: its key, and how to open it. */
export type Wanted<T> = { key: string; open: () => T };

/**
 * The resource of `wanted`: `current` while it has the same key, else `null` when nothing is wanted, else a new one from
 * `wanted.open`. It closes `current` with `close` when the key changes.
 */
export function sync<T>(
	current: Keyed<T> | null,
	wanted: Wanted<T> | null,
	close: (value: T) => void,
): Keyed<T> | null {
	if (current !== null && current.key === wanted?.key) return current;

	if (current !== null) close(current.value);

	return wanted === null ? null : { key: wanted.key, value: wanted.open() };
}
