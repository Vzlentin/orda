// The fixture check: `node fixture-check.mjs <harness> <workflows> <projects>` takes three checkouts built with `npm ci`,
// and fails when a recorded file of tests/fixtures does not match its schema in them, when a file is in no row of ROWS,
// in more than one row, or named by a row but missing, or when a row has neither a schema nor a skip. It also fails when
// `VERSION` or `PROJECTS_VERSION` of src/host.rs is missing, or differs from `PROTOCOL_VERSION` of the harness checkout or
// `PROJECTS_PROTOCOL_VERSION` of the projects checkout. A value matches a schema when a branch of the schema checks it and
// its clean by that branch removes nothing, so that an unknown key also fails.
import { existsSync, readdirSync, readFileSync } from "node:fs"
import { createRequire } from "node:module"
import { dirname, join, relative, resolve } from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"

const [harness, workflows, projects] = process.argv.slice(2)
const ROOT = dirname(dirname(fileURLToPath(import.meta.url)))
const FIXTURES = join(ROOT, "tests/fixtures")

function load(path) {
	return import(pathToFileURL(resolve(path)).href)
}

function walk(dir) {
	return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
		const path = join(dir, entry.name)
		return entry.isDirectory() ? walk(path) : [relative(FIXTURES, path)]
	})
}

function exact(object, keys) {
	return typeof object === "object" && object !== null && Object.keys(object).sort().join() === keys.join()
}

function values(file, unwrap) {
	const text = readFileSync(join(FIXTURES, file), "utf8")
	if (unwrap === "one") return [["", JSON.parse(text)]]
	if (unwrap === "array") return JSON.parse(text).map((value, index) => [`[${index}]`, value])
	return text
		.split("\n")
		.map((line, index) => [`:${index + 1}`, line])
		.filter(([, line]) => line.trim() !== "")
		.map(([at, line]) => {
			const record = JSON.parse(line)
			if (unwrap === "reply") {
				if (!exact(record, ["ok", "value"]) || record.ok !== true) throw new Error(`${file}${at} is not {ok:true, value}`)
				return [at, record.value]
			}
			if (!exact(record, ["event"])) throw new Error(`${file}${at} is not {event}`)
			return [at, record.event]
		})
}

function extra(value, clean, path = "") {
	if (typeof value !== "object" || value === null) return []
	return Object.keys(value).flatMap((key) =>
		clean !== null && typeof clean === "object" && key in clean
			? extra(value[key], clean[key], `${path}/${key}`)
			: [`${path}/${key}`],
	)
}

try {
	if (harness === undefined || workflows === undefined || projects === undefined) {
		throw new Error("usage: node tools/fixture-check.mjs <harness> <workflows> <projects>")
	}
	const { Value } = await load(createRequire(resolve(workflows, "package.json")).resolve("typebox/value"))
	const H = await load(join(harness, "dist/protocol/index.js"))
	// projects has no protocol index: its schemas are in one module for each topic.
	const J = Object.assign(
		{},
		...(await Promise.all(["project", "item", "project-watch"].map((name) => load(join(projects, `dist/protocol/${name}.js`))))),
	)
	const { LISTED } = await load(join(workflows, "dist/cli/commands/list.js"))
	const { SHOWN } = await load(join(workflows, "dist/cli/commands/show.js"))
	const { CATALOG_ENTRY } = await load(join(workflows, "dist/cli/commands/outline.js"))

	const ROWS = [
		{
			files: ["board", "built", "contract", "home", "home-versions", "library", "log", "map", "new", "recorded"].map((dir) => `${dir}/list.json`),
			schema: LISTED,
			unwrap: "array",
		},
		{
			files: [
				"built/show-20261113T130002-b0b0b002.json",
				"log/show-20261116T130809-20e6ac23.json",
				"map/show-20261109T074611-83f4987b.json",
				"map/show-20261116T070900-5e6f7a8b.json",
				"map/show-20261116T133947-9f34716b.json",
				"map/show-20261116T150000-7c0d1e2f.json",
				"map/show-20261116T151000-3a4b5c6d.json",
				"map/show-20261116T175218-927f0fc2.json",
				"recorded/show-20261109T074611-83f4987b.json",
				"recorded/show-20261111T013051-f7407333.json",
				"recorded/show-20261111T035447-ee47717c.json",
				"recorded/show-20261111T035517-c535672c.json",
				"recorded/show-20261111T080954-93273ab7.json",
			],
			schema: SHOWN,
			unwrap: "one",
		},
		{ files: ["new/outline.json"], schema: CATALOG_ENTRY, unwrap: "array" },
		{ files: ["new/outline-ship.json", "new/outline-bad.json"], schema: CATALOG_ENTRY, unwrap: "one" },
		{ files: ["host/message.jsonl"], schema: J.Message, unwrap: "reply" },
		{ files: ["host/rule.jsonl"], schema: J.Rule, unwrap: "reply" },
		{ files: ["host/person-add.jsonl"], schema: J.Person, unwrap: "reply" },
		{ files: ["knowledge/thread-add.jsonl", "knowledge/thread-join.jsonl"], schema: J.Thread, unwrap: "reply" },
		{
			files: [
				"host/thread.jsonl",
				"knowledge/thread-8.jsonl",
				"knowledge/thread-9.jsonl",
				"knowledge/thread-10.jsonl",
				"knowledge/thread-12.jsonl",
				"knowledge/thread-9-logged.jsonl",
			],
			schema: J.ThreadMessages,
			unwrap: "reply",
		},
		{ files: ["host/item.jsonl"], schema: J.StagedItem, unwrap: "reply" },
		{ files: ["host/ask-answer.jsonl", "host/ask-round.jsonl"], schema: H.AskWrite, unwrap: "reply" },
		{ files: ["host/parley-take.jsonl"], schema: H.ParleyAsks, unwrap: "reply" },
		{ files: ["host/parley-end.jsonl"], schema: H.Parley, unwrap: "reply" },
		{ files: ["board/item-list.jsonl"], schema: J.ItemList, unwrap: "reply" },
		{
			files: ["ask", "board", "contract", "host", "items", "knowledge", "preview", "project", "stages", "store"].map((dir) => `${dir}/watch-project.jsonl`),
			schema: J.ProjectState,
			unwrap: "reply",
		},
		{ files: ["contract", "host", "knowledge", "preview", "session", "sessions", "store"].map((dir) => `${dir}/watch-tree.jsonl`), schema: H.TreeReply, unwrap: "reply" },
		{ files: ["session/tree-event.jsonl"], schema: H.TreeEvent, unwrap: "event" },
		{ files: ["project/events.jsonl", "items/events.jsonl", "parley/page-answers.jsonl", "parley/corrected.jsonl"], schema: J.ProjectEvent, unwrap: "event" },
		{
			files: ["hello", "spawn", "input", "stop"].map((name) => `host/${name}.jsonl`),
			skip: "harness has no schema for these replies, only TypeScript types",
		},
		{
			files: ["hello/no-projects.jsonl", "hello/other-projects.jsonl"],
			skip: "hand-written hello replies of a host with no projects entry or one of another protocol version: harness has only a TypeScript type for them",
		},
		{
			files: ["769", "7f3a9c01", "agent", "c0ffee02"].map((handle) => `host/watch-${handle}.jsonl`),
			skip: "harness has no schema for ConversationView and ChildInfo, only TypeScript types",
		},
		{
			files: ["log/log-20261116T130809-20e6ac23-s3.txt", "log/log-20261117T003157-d9d86017.txt"],
			skip: "workflows log prints plain text, with no schema",
		},
		{
			files: ["log/calls-s3.txt"],
			skip: "hand-written step log with call lines: each run of the project orda is of an earlier version for this stack, so its log has no call lines",
		},
		{
			files: ["log/log-20261116T130809-20e6ac23-3f1528d408ae2424.1.txt"],
			skip: "call log recorded with an earlier workflows, in the shape that callText still prints: this stack prints no call of an earlier-version run",
		},
		{
			files: [
				"bin/harness",
				"bin/hc",
				"bin/osascript",
				"bin/powershell.exe",
				"bin/wslpath",
				"browser/open",
				"browser/xdg-open",
				"git/git",
				"drive-run.mjs",
				"harness-fails.sh",
				"editor.sh",
				"workflows.sh",
			],
			skip: "a fake command or a test script, not stack output",
		},
		{
			files: ["clipboard.png"],
			skip: "a hand-made PNG of 1x1 pixel for the image of the clipboard, not stack output",
		},
		{
			files: [
				"vault/_index.md",
				"vault/decisions/_index.md",
				"vault/decisions/knowledge.md",
				"vault/decisions/walk.md",
				"vault/persons/_index.md",
				"vault/persons/sam.md",
			],
			skip: "hand-written notes of a project vault, not stack output",
		},
		{
			files: [
				"_index.md",
				"_log.md",
				"README.md",
				"clean.md",
				"guide/README.md",
				"loose/note.md",
				"markdown-link.md",
				"no-description.md",
				"no-type.md",
			].map((name) => `structure/${name}`),
			skip: "hand-written notes that break the structure of a vault, not stack output",
		},
		{
			files: [
				"flowchart/headstart-v2.md",
				"flowchart/ipython-toolkit.md",
				"flowchart/parley-sequence.md",
				"flowchart/parley.md",
				"flowchart/pi-install.md",
				"flowchart/stack-delivery-plan.md",
				"flowchart/subagent-push.md",
			],
			skip: "Mermaid blocks copied from notes of the vault, not stack output",
		},
		{
			files: ["campaign", "fix", "implement", "judge", "optimize", "rpi", "ship", "thermoloop"].map(
				(name) => `scripts/${name}.js`,
			),
			skip: "workflow scripts, not stack output",
		},
	]

	const failures = []
	const { PROJECTS_PROTOCOL_VERSION } = await load(join(projects, "dist/projects/index.js"))
	const host = readFileSync(join(ROOT, "src/host.rs"), "utf8")
	for (const [name, stack, source] of [
		["VERSION", H.PROTOCOL_VERSION, "PROTOCOL_VERSION of harness"],
		["PROJECTS_VERSION", PROJECTS_PROTOCOL_VERSION, "PROJECTS_PROTOCOL_VERSION of projects"],
	]) {
		const match = new RegExp(`^pub const ${name}: u64 = (\\d+);$`, "m").exec(host)
		if (!match) failures.push(`src/host.rs has no pub const ${name}: u64`)
		else if (Number(match[1]) !== stack) failures.push(`src/host.rs has ${name} ${match[1]}, not ${stack}, the ${source}`)
	}
	const found = walk(FIXTURES).sort()
	for (const file of found) {
		const rows = ROWS.filter((row) => row.files.includes(file))
		if (rows.length === 0) failures.push(`${file} is in no row of tools/fixture-check.mjs`)
		if (rows.length > 1) failures.push(`${file} is in ${rows.length} rows of tools/fixture-check.mjs`)
	}
	for (const row of ROWS) {
		if ((row.skip === undefined) === (row.schema === undefined)) {
			failures.push(`the row of ${row.files[0]} needs either a schema or a skip`)
		}
		for (const file of row.files) {
			if (!existsSync(join(FIXTURES, file))) failures.push(`${file} is named by a row but is missing`)
		}
	}

	let checked = 0
	for (const row of ROWS.filter((row) => row.schema !== undefined)) {
		const branches = row.schema.anyOf ?? [row.schema]
		for (const file of row.files.filter((file) => existsSync(join(FIXTURES, file)))) {
			let entries
			try {
				entries = values(file, row.unwrap)
			} catch (error) {
				failures.push(String(error?.message ?? error))
				continue
			}
			for (const [at, value] of entries) {
				checked += 1
				const cleans = branches.map((branch) => Value.Clean(branch, Value.Clone(value)))
				const pass = branches.some((branch, index) => Value.Check(branch, value) && Value.Equal(cleans[index], value))
				if (pass) continue
				const why = branches.map((branch, index) => {
					const errors = [...Value.Errors(branch, value)].map((error) => `${error.instancePath} ${error.message}`)
					const keys = Value.Check(branch, value) ? extra(value, cleans[index]) : []
					return `  branch ${index}: ${errors.length > 0 ? errors.join("; ") : "checks"}${keys.length > 0 ? `; extra keys ${keys.join(", ")}` : ""}`
				})
				failures.push(`${file}${at} does not match its schema\n${why.join("\n")}`)
			}
		}
	}

	if (failures.length > 0) throw new Error(failures.join("\n"))
	console.log(`${found.length} fixture files, ${checked} values checked`)
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
