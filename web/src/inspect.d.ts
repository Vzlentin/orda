/**
 * The inspect view of `@vzlentin/harness`, which the Orda server serves at `/assets/inspect.js`. The build keeps the
 * import as it is. The `paths` entry of `web/tsconfig.json` maps `/assets/inspect.js` to this file.
 */

/** The conversation to show: the project agent of `project`, or one handle or conversation of it. */
export type InspectTarget = {
	readonly project: string;
	readonly handle?: string;
	readonly conversation?: string;
};

/** A mounted view. `interrupt()` tells whether it stopped a turn; `close()` stops its streams and removes it. */
export type InspectView = {
	interrupt(): boolean;
	close(): void;
};

/** Draws the conversation of `target` in `container`, and follows it until `close()`. */
export declare function mountInspect(
	container: HTMLElement,
	target: InspectTarget,
	options?: { readonly onTitle?: (title: string) => void },
): InspectView;
