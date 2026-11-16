// The drive of Orda: a tester session drives a release build of Orda in a terminal of `tools/term.py`, as a user does,
// along the path of `docs/drive.md`, and reports each step with the screen text as evidence. `--repo` is the Orda
// checkout under test (default: the checkout of the start), `--harness` and `--workflows` are checkouts to drive in
// place of the commands on `PATH`, and `--contract` is a drive contract that the tester also tries. The programs under
// test get a Pi agent folder with no packages (`tools/pi-agent.sh`). Before the host starts, the drive loads the store
// of `tools/drive-store.json` into the project, so that the tester has a message to give as the source of a rule. Then
// it checks the version of the host's workflows task before the tester starts (`tools/stack-check.mjs`).
//
// The folders come from `tools/drive-folder.sh`. The drive keeps its state in `S`, the folder `drive` of the folder of
// the run, and runs the project `qa` there. The sockets go through `T`, `/tmp/drive-<run>`: it takes the socket of
// `term.py`, and its link `T/state` to `S/state` is the `XDG_STATE_HOME` of the programs under test, so that the socket
// of the harness host also keeps a short path (104 bytes at most on macOS). At the end the drive always removes `T`. A
// pass keeps only the answers of the tester in `S`, and a fail keeps all of `S`. The result field `answers` and the
// report name the answer files that are left.
export const meta = {
	description: "Drive Orda as a user does along docs/drive.md, and report each step of the path.",
	args: {
		repo: { type: "string" },
		harness: { type: "string" },
		workflows: { type: "string" },
		contract: { type: "string" },
		budget: { type: "number", default: 30 },
	},
	exit: { passed: 0, failed: 1 },
	outline: [
		{ kind: "agent", role: "tester", label: "path" },
		{ kind: "agent", role: "tester", label: "contract" },
	],
}

const PROJECT = "qa"
const MODEL = { "*": { model: "claude-pool/claude-sonnet-5-5", thinking: "medium" } }
const top = await sh(["git", "rev-parse", "--show-toplevel"])
const FOLDER = `sh ${q(`${top}/tools/drive-folder.sh`)}`
const SEED = `${top}/tools/drive-store.json`
const [S, T] = (await sh(`${FOLDER} open ${q(runId)}`)).split("\n")
const ENV = `${S}/env.sh`
const SOCK = `${T}/term.sock`
const term = `uv run -q ${q(`${top}/tools/term.py`)}`
const titles = (await sh(`grep -E '^[0-9]+\\. ' ${q(`${top}/docs/drive.md`)}`))
	.split("\n")
	.map((line) => line.replace(/^\d+\.\s+/, "").replace(/\.$/, ""))
const PID = q(`${S}/serve.pid`)
const STOP_SERVE = `if [ -f ${PID} ]; then p=$(cat ${PID}); kill -TERM $p 2>/dev/null; i=0; while kill -0 $p 2>/dev/null && [ $i -lt 20 ]; do sleep 0.1; i=$((i+1)); done; kill -KILL $p 2>/dev/null; fi`

/** `text` as one shell argument. */
function q(text) {
	return `'${String(text).split("'").join(`'\\''`)}'`
}

/** A command that writes `text` to the file `path`, and makes it a program when `exec` is set. */
function write(path, text, { exec = false } = {}) {
	return `printf '%s' ${q(text)} > ${q(path)}${exec ? ` && chmod +x ${q(path)}` : ""}`
}

/** A shell program of `lines`. */
function script(...lines) {
	return ["#!/bin/sh", ...lines, ""].join("\n")
}

/** A failure that ends the drive before the tester answered the path, with the lines of the report that explain it. */
class Stop extends Error {
	constructor(reason, lines = []) {
		super(reason)
		this.lines = lines
	}
}

/** A failure of the tester, or of the write of its answer, with the first line of the error in `detail`. */
class Failed extends Stop {
	constructor(error) {
		const detail = String(error?.message ?? error).split("\n")[0]
		super(`the tester failed: ${detail}`)
		this.detail = detail
	}
}

/** An answer of the tester that does not follow the form, with the reason. */
class Form extends Error {}

/**
 * The lines of each section of `answer`, which must be the sections `names` in order, each with at least one line.
 * Blank lines, code fences and the text before the first section are skipped. A section that holds only `none` is
 * empty.
 */
function sections(answer, names) {
	const found = []
	for (const raw of String(answer).split("\n")) {
		const line = raw.trim()
		if (line === "" || line.startsWith("```")) continue
		const head = /^##\s+(.*)$/.exec(line)
		if (head) {
			const name = head[1].trim().toLowerCase()
			if (name !== names[found.length]) {
				throw new Form(`the section \`## ${head[1].trim()}\` comes where \`## ${names[found.length] ?? "nothing"}\` must come`)
			}
			found.push({ name, lines: [] })
		} else if (found.length > 0) found.at(-1).lines.push(line)
	}
	if (found.length < names.length) throw new Form(`no section \`## ${names[found.length]}\``)

	const result = {}
	for (const { name, lines } of found) {
		if (lines.length === 0) throw new Form(`the section \`## ${name}\` is empty, and holds no \`none\``)
		const none = lines.filter((line) => line.toLowerCase() === "none").length
		if (none > 0 && lines.length > 1) throw new Form(`the section \`## ${name}\` holds \`none\` and other lines`)
		result[name] = none > 0 ? [] : lines
	}
	return result
}

/** The steps, findings and not-tested lines of the answer of the tester on the path. */
function parsePath(answer) {
	const { path, findings, "not tested": notTested } = sections(answer, ["path", "findings", "not tested"])
	if (path.length !== titles.length) throw new Form(`the path has ${path.length} lines, not ${titles.length}`)
	const steps = path.map((line, index) => {
		const step = /^(\d+) (pass|fail): (.+)$/.exec(line)
		if (!step) throw new Form(`the line \`${line}\` is not \`<n> pass|fail: <evidence>\``)
		if (Number(step[1]) !== index + 1) throw new Form(`the line ${index + 1} of the path has the number ${step[1]}`)
		return { pass: step[2] === "pass", evidence: step[3] }
	})
	return { steps, findings, notTested }
}

/** The findings and not-tested lines of the answer of the tester on the contract. */
function parseContract(answer) {
	const { findings, "not tested": notTested } = sections(answer, ["findings", "not tested"])
	return { findings, notTested }
}

/** The last lines of the log file `file`, as lines of the report. */
async function tail(file) {
	return (await sh(`tail -n 30 ${q(file)} 2>&1 || true`)).split("\n")
}

/** The Git top level of the checkout `path` of the option `name`, or a failure when `path` is not one. */
async function checkout(name, path) {
	try {
		return await sh(`cd ${q(path)} && t=$(git rev-parse --show-toplevel) && [ "$t" = "$(pwd -P)" ] && echo "$t"`)
	} catch {
		throw new Stop(`--${name} ${path} is not the top level of a Git repository`)
	}
}

/**
 * The checked arguments of the drive: the absolute checkouts, the text of the contract, and the commit of each
 * checkout in `commits`, with `PATH` for `harness` and `workflows` when the drive takes them from `PATH`.
 */
async function resolve() {
	if (typeof args.budget !== "number" || !Number.isFinite(args.budget) || args.budget <= 0) {
		throw new Stop(`--budget ${args.budget} is not a number of minutes above 0`)
	}
	let contract = ""
	if (args.contract) {
		try {
			contract = await sh(`cat ${q(args.contract)}`)
		} catch {
			throw new Stop(`--contract ${args.contract} is not a file that the drive can read`)
		}
	}
	const inputs = {
		repo: args.repo ? await checkout("repo", args.repo) : top,
		harness: args.harness ? await checkout("harness", args.harness) : undefined,
		workflows: args.workflows ? await checkout("workflows", args.workflows) : undefined,
		contract,
	}
	const commits = { orda: await sh(`git -C ${q(inputs.repo)} rev-parse --short HEAD`) }
	for (const name of ["harness", "workflows"]) {
		commits[name] = inputs[name] ? await sh(`git -C ${q(inputs[name])} rev-parse --short HEAD`) : "PATH"
	}
	return { ...inputs, commits }
}

/** Builds each checkout, and writes the programs of `$S/bin`. */
async function build(inputs) {
	phase("build")

	await sh(`mkdir -p ${q(`${S}/bin`)}`)
	const builds = [{ name: "orda", dir: inputs.repo, cmd: "cargo build --release" }]
	for (const name of ["harness", "workflows"]) {
		if (inputs[name]) builds.push({ name, dir: inputs[name], cmd: "{ [ -d node_modules ] || npm ci; } && npm run build" })
	}
	for (const { name, dir, cmd } of builds) {
		const file = `${S}/build-${name}.log`
		log(`build ${name}`)
		if (!(await ok(`cd ${q(dir)} && { ${cmd}; } > ${q(file)} 2>&1`))) {
			throw new Stop(`the build of ${name} failed`, await tail(file))
		}
	}

	await sh(write(`${S}/bin/orda`, script(`exec ${q(`${inputs.repo}/target/release/orda`)} "$@"`), { exec: true }))
	for (const name of ["harness", "workflows"]) {
		if (inputs[name]) {
			await sh(write(`${S}/bin/${name}`, script(`exec node ${q(`${inputs[name]}/dist/cli.js`)} "$@"`), { exec: true }))
		}
	}
	for (const name of ["open", "xdg-open"]) {
		await sh(write(`${S}/bin/${name}`, script(`printf '%s\\n' "$*" >> ${q(`${S}/open.log`)}`), { exec: true }))
	}
}

/**
 * Makes the state of the project, seeds its store, starts Orda in `term.py serve`, waits until Orda shows home, and
 * returns the repository of the project and the seeded message `{ id, thread, text, from, person }`. The repository is
 * under the real path of `S`, because harness finds the project of a command from the real path of its directory
 * (`/private/tmp` on macOS, not `/tmp`).
 */
async function start(inputs) {
	phase("start")

	const repo = `${await sh(`mkdir -p ${q(S)} && cd ${q(S)} && pwd -P`)}/repo`
	const config = `${S}/config`
	const entries = JSON.parse(
		await sh(`cat "\${XDG_CONFIG_HOME:-$HOME/.config}/harness/entries.json" 2>/dev/null || echo '{}'`),
	)
	if (inputs.workflows) entries.workflows = `${inputs.workflows}/dist/entry.js`
	await sh(
		[
			`mkdir -p ${q(`${config}/harness`)} ${q(`${config}/workflows`)} ${q(`${S}/state`)}`,
			`ln -sfn "\${XDG_CONFIG_HOME:-$HOME/.config}/git" ${q(`${config}/git`)}`,
			write(`${config}/harness/projects.json`, `${JSON.stringify({ [PROJECT]: repo })}\n`),
			write(`${config}/harness/entries.json`, `${JSON.stringify(entries, null, "\t")}\n`),
			write(`${config}/workflows/agents.json`, `${JSON.stringify(MODEL)}\n`),
			write(
				ENV,
				[
					`export XDG_STATE_HOME=${q(`${T}/state`)} XDG_CONFIG_HOME=${q(config)} PATH=${q(`${S}/bin`)}:"$PATH"`,
					"unset HC_TERMINAL_ID HARNESS_PROJECT ORDA_HARNESS ORDA_WORKFLOWS",
					"",
				].join("\n"),
			),
			`sh ${q(`${top}/tools/pi-agent.sh`)} ${q(`${S}/pi-agent`)} ${q(ENV)}`,
		].join(" && "),
	)
	await sh(
		`. ${q(ENV)} && [ -d ${q(`${repo}/.git`)} ] || { mkdir -p ${q(repo)} && cd ${q(repo)} && git init -q -b main && printf 'print("hello")\\n' > hello.py && git add -A && git commit -qm 'chore: start'; }`,
	)

	// The store gets one thread with a received message before the host starts, because the load needs a stopped host
	// and an empty store. A second start in the same `S` finds the store and loads nothing.
	const store = `${S}/state/harness/${PROJECT}`
	const seedLog = `${S}/seed.log`
	if (
		!(await ok(
			`[ -e ${q(`${store}/durable.sqlite`)} ] || { . ${q(ENV)} && cd ${q(repo)} && harness --project ${PROJECT} store load ${q(SEED)} > ${q(seedLog)} 2>&1; }`,
		))
	) {
		const lines = await tail(seedLog)
		throw new Stop(`the seed of the store failed: ${lines[0]}`, lines)
	}

	// The host starts with the `harness` of the drive, then the check reaches it as the `workflows` of the drive does.
	const check = `${S}/check.log`
	const workflows = inputs.workflows ? q(inputs.workflows) : `"$(command -v workflows)"`
	if (
		!(await ok(
			[
				`. ${q(ENV)}`,
				`cd ${q(repo)}`,
				`{ harness --project ${PROJECT} tree > /dev/null && node ${q(`${top}/tools/stack-check.mjs`)} ${workflows} ${PROJECT}; } > ${q(check)} 2>&1`,
			].join(" && "),
		))
	) {
		const lines = await tail(check)
		throw new Stop(`the stack check failed: ${lines[0]}`, lines)
	}

	// The host gives the seeded message new IDs, and writes them to `store.json` soon after it starts.
	const file = `${store}/store.json`
	const seed = JSON.parse(await sh(`cat ${q(SEED)}`))
	const message = seed.threads[0].messages[0]
	const person = seed.persons.find((p) => p.id === message.from)
	if (!(await ok(`i=0; while [ ! -f ${q(file)} ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; [ -f ${q(file)} ]`))) {
		throw new Stop(`the host of ${PROJECT} wrote no store.json in 10 s`)
	}
	const written = JSON.parse(await sh(`cat ${q(file)}`))
	const seeded = written.threads.flatMap((thread) => thread.messages).find((m) => m.text === message.text)
	if (!seeded) throw new Stop(`the store of ${PROJECT} has no seeded message`)

	await sh(
		[
			STOP_SERVE,
			`rm -f ${q(SOCK)}`,
			`. ${q(ENV)}`,
			`cd ${q(repo)}`,
			`nohup ${term} serve ${q(SOCK)} 120 34 --deadline ${args.budget * 60} -- orda ${PROJECT} > ${q(`${S}/serve.log`)} 2>&1 < /dev/null &`,
			`echo $! > ${PID}`,
		].join("\n"),
	)
	if (!(await ok(`i=0; while [ ! -S ${q(SOCK)} ] && [ $i -lt 120 ]; do sleep 1; i=$((i+1)); done; [ -S ${q(SOCK)} ]`))) {
		throw new Stop("the socket of term.py did not come in 120 s", await tail(`${S}/serve.log`))
	}
	const seen = await sh(`${term} send ${q(SOCK)} wait 60 'tab library' 2>&1 || true`)
	if (seen !== "seen") {
		const screen = await sh(`${term} send ${q(SOCK)} screen plain 2>&1 || true`)
		throw new Stop(`Orda did not show home in 60 s: ${seen.split("\n")[0]}`, screen.split("\n"))
	}
	return {
		repo,
		seeded: { id: seeded.id, thread: seeded.thread, text: message.text, from: person.name, person: person.id },
	}
}

/**
 * The answer of the tester to `prompt` in the turn `turn`, kept in `$S/answer-<turn>.md`. A failure of the tester or of
 * the write throws `Failed`.
 */
async function ask(tester, turn, prompt) {
	try {
		const answer = await tester.ask(prompt)
		await sh(write(`${S}/answer-${turn}.md`, String(answer)))
		return answer
	} catch (error) {
		throw new Failed(error)
	}
}

/** The path in the answer `answer`, or a `Stop` when the answer does not follow the form. */
function parseOrStop(answer) {
	try {
		return parsePath(answer)
	} catch (error) {
		if (!(error instanceof Form)) throw error
		throw new Stop(`the answer of the tester does not follow the form: ${error.message}`)
	}
}

/**
 * Runs the tester on the path in the project with the repository `repo` and the seeded message `seeded`, then on the
 * contract when there is one, and returns its steps and findings.
 */
async function test({ contract, commits }, { repo, seeded }) {
	phase("path")

	const facts = [
		`- The environment file: \`${ENV}\`.`,
		`- The project: \`${PROJECT}\`, with the repository \`${repo}\`.`,
		`- The socket \`${SOCK}\`, where the drive already runs \`orda ${PROJECT}\` at 120x34. Its folder \`${T}\` takes the socket of another \`serve\`.`,
		`- The state folder: \`${T}/state\` (\`$XDG_STATE_HOME\`).`,
		`- The seeded message: thread \`${seeded.thread}\`, message \`${seeded.id}\`, from ${seeded.from} (person ${seeded.person}): \`${seeded.text}\`.`,
		`- The log of the fake \`open\`: \`${S}/open.log\`.`,
		`- The path: \`${top}/docs/drive.md\`. The terminal tool: \`${top}/tools/term.py\`.`,
		`- The commits under test: ${Object.entries(commits).map(([name, commit]) => `${name} ${commit}`).join(", ")}.`,
		`- The time of the drive: ${args.budget} min.`,
	].join("\n")
	const tester = session("tester")
	const first = await ask(tester, "path", prompts.drive({ drive: facts, steps: String(titles.length) }))
	const path = parseOrStop(first)
	const findings = [...path.findings]
	const notTested = [...path.notTested]

	if (contract) {
		phase("contract")

		try {
			const answer = await ask(
				tester,
				"contract",
				`## drive contract\n\n${contract}\n\nIn the same Orda, try each thing that this contract says a user can do. Answer only with this form, with no step line:\n\n\`\`\`\n## findings\n1. <what looks wrong>: \`<screen text>\`\n## not tested\n- <what, and why>\n\`\`\`\n\nAn empty section holds \`none\`.`,
			)
			const turn = parseContract(answer)
			findings.push(...turn.findings)
			notTested.push(...turn.notTested)
		} catch (error) {
			if (error instanceof Failed) findings.push(`the contract turn of the tester failed: ${error.detail}`)
			else if (error instanceof Form) findings.push(`the contract turn of the tester does not follow the form: ${error.message}`)
			else throw error
		}
	}

	return { steps: path.steps, findings, notTested }
}

/** The answer of the tester with the commits under test, or the failure that ended the drive before it. */
async function drive() {
	let commits = {}
	try {
		const inputs = await resolve()
		commits = inputs.commits
		await build(inputs)
		const project = await start(inputs)
		return { commits, answer: await test(inputs, project) }
	} catch (error) {
		if (!(error instanceof Stop)) throw error
		return { commits, failure: { reason: error.message, lines: error.lines } }
	}
}

/**
 * Stops Orda and every process of the drive, closes the folders of the drive (`tools/drive-folder.sh`), and returns
 * the answer files that are left.
 */
async function end(passed) {
	await ok(
		[
			`[ -S ${q(SOCK)} ] && ${term} send --timeout 5 ${q(SOCK)} quit > /dev/null 2>&1`,
			STOP_SERVE,
			`targets=""`,
			`for d in ${q(S)} ${q(T)}; do`,
			`  [ -d "$d" ] || continue`,
			`  for p in $(lsof -t +D "$(cd "$d" && pwd -P)" 2>/dev/null | sort -u); do`,
			`    [ "$p" = "$$" ] && continue`,
			`    if [ "$(ps -o pgid= -p "$p" | tr -d ' ')" = "$p" ]; then targets="$targets -$p"; else targets="$targets $p"; fi`,
			`  done`,
			`done`,
			`if [ -n "$targets" ]; then kill -TERM -- $targets 2>/dev/null; sleep 3; kill -KILL -- $targets 2>/dev/null; fi`,
			`true`,
		].join("\n"),
	)
	const kept = await sh(`${FOLDER} close ${q(runId)} ${passed ? "passed" : "failed"} || true`)
	return kept.split("\n").filter((line) => line !== "")
}

let verdict
let answers

try {
	const { commits, answer, failure } = await drive()

	phase("report")

	const steps = titles.map((title, index) => {
		const step = answer?.steps[index] ?? { pass: false, evidence: "not reached" }
		return { step: index + 1, title, pass: step.pass, evidence: step.evidence }
	})
	const findings = answer?.findings ?? []
	const passed = steps.filter((step) => step.pass).length
	const status = passed === steps.length ? "passed" : "failed"
	verdict = { commits, answer, failure, steps, findings, passed, status }
} finally {
	answers = await end(verdict?.status === "passed")
}

const { commits, answer, failure, steps, findings, passed, status } = verdict
const report = [
	`drive ${passed} of ${steps.length} · orda ${commits.orda ?? "not built"} · project ${PROJECT}`,
	...steps.map((step) => `${step.pass ? "✓" : "✗"} ${step.step}  ${step.title}: ${step.evidence}`),
	...findings,
	...(failure ? [failure.reason, ...failure.lines] : []),
	...answers.map((file) => `answer ${file}`),
	...(status === "failed" ? [`state ${S}`] : []),
]

return {
	status,
	steps,
	findings,
	notTested: answer?.notTested ?? [],
	failure: failure?.reason,
	state: S,
	commits,
	report,
	answers,
}
