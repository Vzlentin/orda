/**
 * The built page: `vp build` writes it to `dist/web/`, and the server gives its files. `GET /` gives `index.html`, and
 * a `GET` of a path under the folder gives that file, for the HTML, JavaScript, CSS, JSON and SVG files only.
 */
import { readFile, stat } from "node:fs/promises";
import type { IncomingMessage, ServerResponse } from "node:http";
import { extname, isAbsolute, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { HttpError } from "./http.ts";

/** The folder of the built page. It is at the same place from `src/server/` and from `dist/server/`. */
export const WEB_DIR = fileURLToPath(new URL("../../dist/web", import.meta.url));

/** The content type of each extension that the server gives. A file with another extension gets 404. */
const CONTENT_TYPES = new Map([
	[".html", "text/html; charset=utf-8"],
	[".js", "text/javascript; charset=utf-8"],
	[".css", "text/css; charset=utf-8"],
	[".json", "application/json; charset=utf-8"],
	[".svg", "image/svg+xml"],
]);

/**
 * Replies the file of the page in `webDir` that `GET <url>` names, and tells whether it did. A path out of `webDir`,
 * a file that does not exist or that has another extension, and a method other than `GET` are not handled. `GET /`
 * with no `index.html` in `webDir` throws a 503 `HttpError`.
 */
export async function servePage(req: IncomingMessage, res: ServerResponse, url: URL, webDir: string): Promise<boolean> {
	if (req.method !== "GET") return false;

	const index = url.pathname === "/";
	const path = resolve(webDir, `.${index ? "/index.html" : url.pathname}`);
	const inside = relative(webDir, path);
	const type = CONTENT_TYPES.get(extname(path));

	if (inside === ".." || inside.startsWith(`..${sep}`) || isAbsolute(inside) || type === undefined) return false;

	const file = await stat(path).catch(() => null);

	if (file === null || !file.isFile()) {
		if (index) throw new HttpError(503, `${path}: the page is not built, run npm run build`);

		return false;
	}

	res.writeHead(200, { "content-type": type, "cache-control": "no-cache" });
	res.end(await readFile(path));

	return true;
}
