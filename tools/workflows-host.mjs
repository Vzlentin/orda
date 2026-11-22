// The host connection of the drive tools: `connectHost(from, project)` finds the workflows package of <from> (a
// checkout, or the real path of the `workflows` command), connects to the running host of <project> with the harness
// client of that package, and returns `{ dir, host }`, where `dir` is the folder of the package.
import { existsSync, readFileSync, realpathSync } from "node:fs"
import { createRequire } from "node:module"
import { dirname, join } from "node:path"
import { pathToFileURL } from "node:url"

function named(dir) {
	const manifest = join(dir, "package.json")
	return existsSync(manifest) && JSON.parse(readFileSync(manifest, "utf8")).name === "@vzlentin/workflows"
}

export async function connectHost(from, project) {
	let dir = realpathSync(from)
	while (!named(dir)) {
		if (dirname(dir) === dir) throw new Error(`${from} is in no @vzlentin/workflows package`)
		dir = dirname(dir)
	}
	const client = createRequire(join(dir, "package.json")).resolve("@vzlentin/harness/client")
	const { connect } = await import(pathToFileURL(client).href)
	const host = await connect({ project, start: false })
	if (host === undefined) throw new Error(`no harness host for ${project}`)
	return { dir, host }
}
