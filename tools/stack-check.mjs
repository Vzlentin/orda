// The stack check of a drive: `node stack-check.mjs <path> <host>` takes the workflows package of <path> (a
// checkout, or the real path of the `workflows` command), and fails when the harness host <host> has another version
// of the task of that workflows. A `start` with the version -1 gives the version of the host and creates no task.
import { join } from "node:path"
import { pathToFileURL } from "node:url"
import { connectHost } from "./host-client.mjs"

const [from, name] = process.argv.slice(2)

try {
	const { dir, client: host } = await connectHost(from, "@vzlentin/workflows", name)
	try {
		const { TASK } = await import(pathToFileURL(join(dir, "dist/run/version.js")).href)
		try {
			await host.request({ type: "start", kind: TASK.name, version: -1, input: null, key: "drive-check" })
			throw new Error(`the host took version -1 of ${TASK.name}`)
		} catch (error) {
			const found = /^This host has version (\d+) of /.exec(error.message)
			if (!found) throw error
			if (Number(found[1]) !== TASK.version) {
				throw new Error(`This host has version ${found[1]} of ${TASK.name}, not ${TASK.version}`)
			}
		}
	} finally {
		host.close()
	}
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
