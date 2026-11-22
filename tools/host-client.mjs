// The host connection of the drive tools: `connectHost(from, packageName, host)` finds the package <packageName> of
// <from> (a checkout, or the real path of a command of that package), connects to the running harness host <host> with
// the harness client of that package, and returns `{ dir, client }`, where `dir` is the folder of the package.
import { existsSync, readFileSync, realpathSync } from "node:fs"
import { createRequire } from "node:module"
import { dirname, join } from "node:path"
import { pathToFileURL } from "node:url"

function named(dir, packageName) {
	const manifest = join(dir, "package.json")
	return existsSync(manifest) && JSON.parse(readFileSync(manifest, "utf8")).name === packageName
}

export async function connectHost(from, packageName, host) {
	let dir = realpathSync(from)
	while (!named(dir, packageName)) {
		if (dirname(dir) === dir) throw new Error(`${from} is in no ${packageName} package`)
		dir = dirname(dir)
	}
	const path = createRequire(join(dir, "package.json")).resolve("@vzlentin/harness/client")
	const { connect } = await import(pathToFileURL(path).href)
	const client = await connect({ host, start: false })
	if (client === undefined) throw new Error(`no harness host ${host}`)
	return { dir, client }
}
