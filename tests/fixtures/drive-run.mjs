// Runs `.workflows/scripts/drive.js` with stubs of the globals of a workflows script, and prints its result, the prompts
// of the tester and the shell calls as JSON. It runs no terminal and no model, and of the shell commands only the
// write of `S/seed.json` and, with `environment`, the commands of the environment, in the folder of the scenario.
//
// Usage: node drive-run.mjs <scenario.json>. The scenario has `folder` (where `S` and `T` go), `args`, `answers` (the
// answers of the tester in order, a string or `{ "error": <message> }`), `clock` (the answers of `date +%s` in order,
// none by default), `running` (the answers of the check that Orda still runs, in order, none by default), `deadline`
// (the answer of `term.py` to a new deadline, `ok` by default), `store` (`"absent"` when the store of the project does
// not exist yet, so that the drive seeds it; by default it exists) and `environment` (when true, it also
// runs the command that makes the environment file and the command that makes the memory folder of the project, in
// `S`; the runner does not run `git init`, so it makes `.git/info` of the project before the memory command). The
// runner runs the `grep` of the steps of the path for real, and answers the check of a checkout (`args.repo`,
// `args.harness`, `args.workflows`, `args.projects`) with the real path of the folder, or a failure when the folder
// does not exist. It answers `git -C <checkout> rev-parse HEAD` with `heads[<name>]` of the scenario, or else with the
// fixed commit `HEAD`, and `--short` with `abc1234`. It runs each `cat` for real. It answers the read
// of the store (`tools/store-read.mjs`) with a store whose seeded message is in thread 7 with the ID 8,
// written to the log of the read.
import { execSync } from "node:child_process"
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const root = join(dirname(fileURLToPath(import.meta.url)), "../..")
const scenario = JSON.parse(readFileSync(process.argv[2], "utf8"))
const S = join(scenario.folder, "drive")
const T = join(scenario.folder, "t")
const answers = [...scenario.answers]
const clock = [...(scenario.clock ?? [])]
const running = [...(scenario.running ?? [])]
const prompts = []
const calls = []
// The project of the drive, `<real path of S>/repo`, known once the drive asks for the real path of `S`.
let repo = null

// The commit of a checkout that the scenario gives no head for.
const HEAD = "fedcba9876543210fedcba9876543210fedcba98"
const seed = JSON.parse(readFileSync(join(root, "tools/drive-store.json"), "utf8"))
const read = {
	persons: [{ id: 3, name: "Sam" }],
	threads: [
		{
			id: 7,
			topic: "main branch",
			persons: [3],
			messages: [{ id: 8, thread: 7, person: 3, state: "received", text: seed.threads[0].messages[0].text }],
		},
	],
}

function next(list, name) {
	if (list.length === 0) throw new Error(`the scenario has no more ${name}`)
	return list.shift()
}

function sh(cmd) {
	const text = Array.isArray(cmd) ? cmd.join(" ") : cmd
	calls.push({ fn: "sh", cmd: text })
	if (scenario.environment && text.includes("/tools/pi-agent.sh' ")) {
		execSync(text, { shell: "/bin/sh" })
		return ""
	}
	if (scenario.environment && repo !== null && text.startsWith(`mkdir -p '${repo}/.optmem' `)) {
		mkdirSync(join(repo, ".git/info"), { recursive: true })
		execSync(text, { shell: "/bin/sh" })
		return ""
	}
	if (text === "git rev-parse --show-toplevel") return root
	const checkout = text.match(/^cd '(.*)' && t=\$\(git rev-parse --show-toplevel\) /)
	if (checkout) return realpathSync(checkout[1].split("'\\''").join("'"))
	if (text.includes("drive-folder.sh") && text.includes(" open ")) return `${S}\n${T}`
	if (text.startsWith("grep -E")) return execSync(text, { shell: "/bin/sh", encoding: "utf8" }).trimEnd()
	const head = text.match(/^git -C '(.*)' rev-parse HEAD$/)
	if (head) {
		const path = head[1].split("'\\''").join("'")
		const name = ["harness", "workflows", "projects"].find((key) => scenario.args?.[key] && realpathSync(scenario.args[key]) === path)
		return scenario.heads?.[name] ?? HEAD
	}
	if (text.startsWith("git -C")) return "abc1234"
	if (text === "git rev-parse --short HEAD") return "def5678"
	if (text === "date +%s") return String(next(clock, "clock values"))
	if (text.includes("wait 60 'tab library'")) return "seen"
	if (text.includes("' deadline ")) return scenario.deadline ?? "ok"
	if (text.includes("harness/entries.json")) return "{}"
	if (text.startsWith("cat '")) return readFileSync(text.slice(5, -1), "utf8")
	if (text.endsWith("&& pwd -P")) {
		mkdirSync(S, { recursive: true })
		repo = join(realpathSync(S), "repo")
		return realpathSync(S)
	}
	if (text.startsWith("printf ") && text.endsWith("/seed.json'")) {
		mkdirSync(S, { recursive: true })
		execSync(text, { shell: "/bin/sh" })
	}
	return ""
}

function ok(cmd) {
	calls.push({ fn: "ok", cmd })
	if (cmd.includes("screen plain") && cmd.includes("ended*")) return next(running, "answers of the Orda check")
	if (cmd.startsWith("[ -e") && cmd.includes("durable.sqlite")) return scenario.store !== "absent"
	const storeRead = cmd.match(/\/tools\/store-read\.mjs' .* > '(.*)' 2>&1$/)
	if (storeRead) {
		mkdirSync(S, { recursive: true })
		writeFileSync(storeRead[1], `${JSON.stringify(read)}\n`)
	}
	return true
}

function session(name) {
	return {
		ask: async (prompt) => {
			prompts.push({ session: name, prompt })
			const answer = next(answers, "answers of the tester")
			if (typeof answer === "object") throw new Error(answer.error)
			return answer
		},
	}
}

const script = readFileSync(join(root, ".workflows/scripts/drive.js"), "utf8").replace("export const meta", "const meta")
const AsyncFunction = (async () => {}).constructor
const run = new AsyncFunction("args", "runId", "sh", "ok", "session", "prompts", "phase", "log", "Date", script)
const Date = () => {
	throw new Error("Date is not available in workflow scripts")
}
const result = await run(
	{ budget: 30, ...scenario.args },
	"drive-test",
	async (cmd) => sh(cmd),
	async (cmd) => ok(cmd),
	session,
	{ drive: (inputs) => `drive prompt\n${inputs.drive}\nsteps ${inputs.steps}` },
	() => {},
	() => {},
	Date,
)
process.stdout.write(`${JSON.stringify({ result, prompts, calls })}\n`)
