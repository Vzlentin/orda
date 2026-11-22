// The read of the asks of a drive: `node ask-read.mjs <path> <host>` takes the harness client of the workflows
// package of <path> (a checkout, or the real path of the `workflows` command), and prints every ask of the running
// harness host <host> as one JSON array, in ID order. No command of the harness prints the asks, and `ask list` gives only the
// open ones, so the read asks `ask read` for the IDs 1, 2, 3 and on, until the host has no such ask.
import { connectHost } from "./host-client.mjs"

const [from, name] = process.argv.slice(2)

try {
	const { client: host } = await connectHost(from, "@vzlentin/workflows", name)
	try {
		const asks = []
		for (let id = 1; ; id++) {
			try {
				asks.push(await host.request({ type: "ask", action: "read", id }))
			} catch (error) {
				if (error?.message === `Unknown ask: ${id}`) break
				throw error
			}
		}
		process.stdout.write(`${JSON.stringify(asks)}\n`)
	} finally {
		host.close()
	}
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
