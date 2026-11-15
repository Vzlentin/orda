// The stack check of a drive: `node stack-check.mjs <path> <project>` takes the workflows package of <path> (a
// checkout, or the real path of the `workflows` command), and fails when the host of <project> has another version of
// the task of that workflows. A `start` with the version -1 gives the version of the host and creates no task.
import { existsSync, readFileSync, realpathSync } from "node:fs"
import { createRequire } from "node:module"
import { dirname, join } from "node:path"
import { pathToFileURL } from "node:url"

const [from, project] = process.argv.slice(2)

function named(dir) {
	const manifest = join(dir, "package.json")
	return existsSync(manifest) && JSON.parse(readFileSync(manifest, "utf8")).name === "@vzlentin/workflows"
}

try {
	let dir = realpathSync(from)
	while (!named(dir)) {
		if (dirname(dir) === dir) throw new Error(`${from} is in no @vzlentin/workflows package`)
		dir = dirname(dir)
	}
	const { TASK } = await import(pathToFileURL(join(dir, "dist/run/version.js")).href)
	const client = createRequire(join(dir, "package.json")).resolve("@vzlentin/harness/client")
	const { connect } = await import(pathToFileURL(client).href)
	const host = await connect({ project, start: false })
	if (host === undefined) throw new Error(`no harness host for ${project}`)
	try {
		await host.request({ type: "start", kind: TASK.name, version: -1, input: null, key: "drive-check" })
		throw new Error(`the host took version -1 of ${TASK.name}`)
	} catch (error) {
		const found = /^This host has version (\d+) of /.exec(error.message)
		if (!found) throw error
		if (Number(found[1]) !== TASK.version) {
			throw new Error(`This host has version ${found[1]} of ${TASK.name}, not ${TASK.version}`)
		}
	} finally {
		host.close()
	}
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
