/**
 * The Orda server: one `node:http` server on each address, all on the same port. Each request goes through the `Host`
 * guard, then the inspect handler of `@vzlentin/harness/inspect`, then the Orda routes, then the files of the built
 * page, else it gets a 404.
 */
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { isIPv6 } from "node:net";
import { createInspectHandler, type InspectHandler } from "@vzlentin/harness/inspect";
import { Type } from "typebox";
import { Value } from "typebox/value";
import { ParleyRefused } from "../parley/check.ts";
import { ParleyNotFound } from "../parley/files.ts";
import { Conflict, errorLine, NotFound } from "../store/database.ts";
import { HttpError, hostIsAddress, sendJson } from "./http.ts";
import { type Ports, routeRequest } from "./routes.ts";
import { servePage, WEB_DIR } from "./web.ts";

export type ServerOptions = Ports & {
	/** Whether a stream, an input and an abort of the inspect handler start the host of a project when none runs. */
	readonly start: boolean;
	/** The addresses to listen on, each an IP address or `localhost`. */
	readonly hosts: readonly string[];
	/** The port of every address. 0 takes a free port, the same one on every address. */
	readonly port: number;
	/** The folder of the built page, `dist/web/` of the package by default. */
	readonly webDir?: string;
};

export type OrdaServer = {
	/** The URL of each address, in the order of the hosts. */
	readonly urls: readonly string[];
	/** Stops listening, closes every connection, which ends each open stream, and waits for the running requests. */
	close(): Promise<void>;
};

/** The address of a listening server. */
const ListenAddress = Type.Object({ port: Type.Integer() });

/**
 * Listens on each address of `options.hosts`, with one server for each. The first address takes the port, and the
 * others listen on the same one. When an address fails, the servers that listen close, and the error is thrown.
 */
export async function startServer(options: ServerOptions): Promise<OrdaServer> {
	const inspect = createInspectHandler({ start: options.start });
	const running = new Set<Promise<void>>();
	const servers: Server[] = [];
	let port = options.port;

	const onRequest = (req: IncomingMessage, res: ServerResponse) => {
		const handled = serve(req, res, inspect, options).catch(() => {
			res.destroy();
		});

		running.add(handled);
		void handled.finally(() => running.delete(handled));
	};

	try {
		for (const host of options.hosts) {
			const server = createServer(onRequest);

			servers.push(server);
			port = await listen(server, host, port);
		}
	} catch (cause) {
		await closeAll(servers);

		throw cause;
	}

	return {
		urls: options.hosts.map((host) => `http://${isIPv6(host) ? `[${host}]` : host}:${port}/`),
		close: async () => {
			await closeAll(servers);
			await Promise.all(running);
		},
	};
}

/**
 * Serves `req`: the `Host` guard, the inspect handler, the Orda routes, the files of the page, else a 404. A refusal
 * or an error replies `{ error }` with its status, or ends the response when its headers went already, such as in a
 * stream.
 */
async function serve(
	req: IncomingMessage,
	res: ServerResponse,
	inspect: InspectHandler,
	options: ServerOptions,
): Promise<void> {
	try {
		if (!hostIsAddress(req.headers.host)) throw new HttpError(403, "Host: expected an IP address or localhost");

		const url = new URL(req.url ?? "/", "http://localhost");

		if (await inspect(req, res)) return;

		if (await routeRequest(req, res, url, options)) return;

		if (await servePage(req, res, url, options.webDir ?? WEB_DIR)) return;

		throw new HttpError(404, `not found: ${req.method} ${url.pathname}`);
	} catch (cause) {
		if (res.headersSent) {
			res.destroy();

			return;
		}

		sendJson(res, statusOf(cause), { error: errorLine(cause) });
	}
}

/**
 * The status of the error `cause`: its own for an `HttpError`, 400 for `ParleyRefused`, 404 for `NotFound` and
 * `ParleyNotFound`, 409 for `Conflict`, else 500.
 */
function statusOf(cause: unknown): number {
	if (cause instanceof HttpError) return cause.status;

	if (cause instanceof ParleyRefused) return 400;

	if (cause instanceof NotFound || cause instanceof ParleyNotFound) return 404;

	if (cause instanceof Conflict) return 409;

	return 500;
}

/** Listens on `port` of `host`, and gives the port, which the system picks for 0. */
function listen(server: Server, host: string, port: number): Promise<number> {
	return new Promise((resolve, reject) => {
		server.once("error", reject);
		server.listen(port, host, () => {
			const address = server.address();

			server.off("error", reject);

			if (Value.Check(ListenAddress, address)) resolve(address.port);
			else reject(new Error(`${host}: the server has no port`));
		});
	});
}

/** Stops each server and closes its connections. A server that does not listen has nothing to close. */
function closeAll(servers: readonly Server[]): Promise<void> {
	const closed = servers.map(
		(server) =>
			new Promise<void>((resolve) => {
				server.close(() => resolve());
				server.closeAllConnections();
			}),
	);

	return Promise.all(closed).then(() => undefined);
}
