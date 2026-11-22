// The drive of Orda: a tester session drives a release build of Orda in a terminal of `tools/term.py`, as a user does,
// along the path of `docs/drive.md`, and reports each step with the screen text as evidence. `--repo` is the Orda
// checkout under test (default: the checkout of the start), and the path, the seed, the tools and the fixtures of the
// drive come from it: only this script and the tester prompt come from the checkout of the start. `--projects` is the
// projects checkout that the drive builds, and whose entry the host loads from the drive's `entries.json`. `--harness`
// and `--workflows` are checkouts to drive in place of the commands on `PATH`, and `--contract` is a drive contract
// that the tester also tries. Each checkout must be at its pin of `tools/stack.json`. The programs under test get a Pi
// agent folder with no packages (`tools/pi-agent.sh`). Before the host starts, the drive loads the store of
// `tools/drive-store.json` into the host with `projects store load`, with the time of the load on its message, so that
// the tester has a message to give as the source of a rule. Then it checks the version of the host's workflows task
// before the tester starts (`tools/stack-check.mjs`), and reads the seeded message back through the projects entry of
// the host (`tools/store-read.mjs`).
//
// A step is passed, failed or pending. After the path, the drive asks the tester once again for the pending steps
// whose needed steps passed or are also asked again, in the same Orda, or in a new one when Orda has ended.
//
// The folders come from `tools/drive-folder.sh`. The drive keeps its state in `S`, the folder `drive` of the folder of
// the run, and runs the host `qa` there. The sockets go through `T`, `/tmp/drive-<run>`: it takes the socket of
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
		projects: { type: "string" },
		contract: { type: "string" },
		budget: { type: "number", default: 30 },
	},
	exit: { passed: 0, failed: 1 },
	outline: [
		{ kind: "agent", role: "tester", label: "path" },
		{ kind: "agent", role: "tester", label: "pending" },
		{ kind: "agent", role: "tester", label: "contract" },
	],
}

/** A failure that ends the drive before the tester answered the path, with the lines of the report that explain it. */
class Stop extends Error {
	constructor(reason, lines = []) {
		super(reason)
		this.lines = lines
	}
}

const HOST = "qa"
/** The checkouts that the drive can take, with a pin in `tools/stack.json` each. */
const CHECKOUTS = ["harness", "workflows", "projects"]
/** The port of the inspect server of the drive. */
const INSPECT_PORT = 7599
const MODEL = { "*": { model: "claude-pool/claude-sonnet-5-5", thinking: "medium" } }
// The commit of the checkout of the start, which gives this script and the tester prompt.
const SCRIPT = await sh(["git", "rev-parse", "--short", "HEAD"])
// The checkout under test: the path, the seed, the tools and the fixtures of the drive come from it.
const top = args.repo ? await checkout("repo", args.repo) : await sh(["git", "rev-parse", "--show-toplevel"])
const FOLDER = `sh ${q(`${top}/tools/drive-folder.sh`)}`
const SEED = `${top}/tools/drive-store.json`
const [S, T] = (await sh(`${FOLDER} open ${q(runId)}`)).split("\n")
const ENV = `${S}/env.sh`
const SOCK = `${T}/term.sock`
const term = `uv run -q ${q(`${top}/tools/term.py`)}`
const titles = (await sh(`grep -E '^[0-9]+\\. ' ${q(`${top}/docs/drive.md`)}`))
	.split("\n")
	.map((line) => line.replace(/^\d+\.\s+/, "").replace(/\.$/, ""))
// The number of each step of the path, in order.
const STEPS = titles.map((_, index) => index + 1)
// The steps that each step needs, from `docs/drive.md`.
const NEEDS = { 2: [1], 3: [2], 4: [3], 5: [4], 6: [4], 7: [6], 9: [8] }
// The minutes of the turn of the pending steps for each step that it asks, at most the budget.
const STEP_MINUTES = 8
const STATES = { pass: "passed", fail: "failed", pending: "pending" }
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

/**
 * The steps `{ step, title, state, evidence }` of the steps `asked`, the findings and the not-tested lines of the
 * answer of the tester. The path has at most one line for each asked step, in order, and an asked step with no line is
 * pending. Each other line after a step line is more evidence of that step.
 */
function parsePath(answer, asked) {
	const { path, findings, "not tested": notTested } = sections(answer, ["path", "findings", "not tested"])
	const lines = new Map()
	let last = 0
	for (const line of path) {
		const match = /^(\d+) (pass|fail|pending): (.+)$/.exec(line)
		if (!match && last > 0) {
			lines.get(last).evidence += ` ${line}`
			continue
		}
		if (!match) throw new Form(`the line \`${line}\` is not \`<n> pass|fail|pending: <evidence>\``)
		const step = Number(match[1])
		if (!asked.includes(step)) throw new Form(`the path has a line for the step ${step}, which was not asked`)
		if (step <= last) throw new Form(`the line for the step ${step} comes after the line for the step ${last}`)
		last = step
		lines.set(step, { state: STATES[match[2]], evidence: match[3] })
	}
	const steps = asked.map((step) => ({
		step,
		title: titles[step - 1],
		...(lines.get(step) ?? { state: "pending", evidence: "no line in the answer" }),
	}))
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
 * The checked arguments of the drive: the absolute checkouts of `--harness`, `--workflows` and `--projects`, the text
 * of the contract, the full commit of each checkout in `heads`, and the commit of each checkout in `commits`, with
 * `PATH` for `harness` and `workflows` when the drive takes them from `PATH`. Each checkout must be at its pin of
 * `tools/stack.json`.
 */
async function resolve() {
	if (typeof args.budget !== "number" || !Number.isFinite(args.budget) || args.budget <= 0) {
		throw new Stop(`--budget ${args.budget} is not a number of minutes above 0`)
	}
	if (!args.projects) throw new Stop("the drive needs --projects <checkout>")
	let contract = ""
	if (args.contract) {
		try {
			contract = await sh(`cat ${q(args.contract)}`)
		} catch {
			throw new Stop(`--contract ${args.contract} is not a file that the drive can read`)
		}
	}
	const inputs = {
		harness: args.harness ? await checkout("harness", args.harness) : undefined,
		workflows: args.workflows ? await checkout("workflows", args.workflows) : undefined,
		projects: await checkout("projects", args.projects),
		contract,
	}
	const pins = JSON.parse(await sh(`cat ${q(`${top}/tools/stack.json`)}`))
	const heads = {}
	const commits = { orda: await sh(`git -C ${q(top)} rev-parse --short HEAD`) }
	for (const name of CHECKOUTS) {
		if (!inputs[name]) {
			commits[name] = "PATH"
			continue
		}
		heads[name] = await sh(`git -C ${q(inputs[name])} rev-parse HEAD`)
		if (heads[name] !== pins[name]) {
			throw new Stop(
				`--${name} ${inputs[name]} is at ${heads[name].slice(0, 7)}, not at the pin ${String(pins[name]).slice(0, 7)} of tools/stack.json`,
			)
		}
		commits[name] = await sh(`git -C ${q(inputs[name])} rev-parse --short HEAD`)
	}
	return { ...inputs, heads, commits }
}

/**
 * Stops the drive when the harness that the `--workflows` checkout bundles is not the `--harness` checkout: a host that
 * workflows starts runs that bundled harness. `npm ci` writes `node_modules/.package-lock.json`, so the check comes
 * after the builds.
 */
async function bundled(inputs) {
	if (!inputs.harness || !inputs.workflows) return
	const lock = JSON.parse(await sh(`cat ${q(`${inputs.workflows}/node_modules/.package-lock.json`)}`))
	const resolved = lock.packages?.["node_modules/@vzlentin/harness"]?.resolved ?? ""
	const commit = resolved.split("#")[1] ?? "none"
	if (commit !== inputs.heads.harness) {
		throw new Stop(
			`the workflows checkout bundles harness ${commit.slice(0, 7)}, not the --harness checkout at ${inputs.heads.harness.slice(0, 7)}: run npm ci in ${inputs.workflows}`,
		)
	}
}

/** Builds each checkout, and writes the programs of `$S/bin`. */
async function build(inputs) {
	phase("build")

	await sh(`mkdir -p ${q(`${S}/bin`)}`)
	const builds = [{ name: "orda", dir: top, cmd: "cargo build --release" }]
	for (const name of CHECKOUTS) {
		if (inputs[name]) builds.push({ name, dir: inputs[name], cmd: "{ [ -d node_modules ] || npm ci; } && npm run build" })
	}
	for (const { name, dir, cmd } of builds) {
		const file = `${S}/build-${name}.log`
		log(`build ${name}`)
		if (!(await ok(`cd ${q(dir)} && { ${cmd}; } > ${q(file)} 2>&1`))) {
			throw new Stop(`the build of ${name} failed`, await tail(file))
		}
	}
	await bundled(inputs)

	await sh(write(`${S}/bin/orda`, script(`exec ${q(`${top}/target/release/orda`)} "$@"`), { exec: true }))
	for (const name of CHECKOUTS) {
		if (inputs[name]) {
			await sh(write(`${S}/bin/${name}`, script(`exec node ${q(`${inputs[name]}/dist/cli.js`)} "$@"`), { exec: true }))
		}
	}
	for (const name of ["open", "xdg-open"]) {
		await sh(write(`${S}/bin/${name}`, script(`printf '%s\\n' "$*" >> ${q(`${S}/open.log`)}`), { exec: true }))
	}
	// The clipboard commands of the drive report no image, so that the drive never reads the clipboard of the machine.
	await sh(write(`${S}/bin/osascript`, script(`echo "Can't make the clipboard into type «class PNGf». (-1700)" >&2`, "exit 1"), { exec: true }))
	await sh(write(`${S}/bin/wslpath`, script(`printf '%s\\n' 'C:\\Temp\\clipboard.png'`), { exec: true }))
	await sh(write(`${S}/bin/powershell.exe`, script("echo empty"), { exec: true }))
	// The editor of the drive adds a block of yours to the file of a thread, and leaves the other files as they are.
	const block = `case "$(basename "$last")" in thread-*.md) printf '\\n## you\\n\\nEdited in the file.\\n' >> "$last" ;; esac`
	await sh(write(`${S}/bin/drive-editor`, script(`for last in "$@"; do :; done`, block), { exec: true }))
}

/**
 * Makes the state of the host, seeds its store, starts the host, reads the seeded message back from the store,
 * starts Orda in `term.py serve`, waits until Orda shows home, and returns the repository of the host, the commands
 * `storeRead` and `askRead` of the store tools, and the seeded message `{ id, thread, text, from, person }`. The
 * repository is under the real path of `S`, because harness finds the host of a command from the real path of its
 * directory (`/private/tmp` on macOS, not `/tmp`).
 */
async function start(inputs) {
	phase("start")

	const repo = `${await sh(`mkdir -p ${q(S)} && cd ${q(S)} && pwd -P`)}/repo`
	const config = `${S}/config`
	// The vault of `qa`, which `VAULT` gives to the agents, so that no agent of the drive writes into the vault of the user.
	const vault = `${S}/state/orda/projects/${HOST}/vault`
	const entries = JSON.parse(
		await sh(`cat "\${XDG_CONFIG_HOME:-$HOME/.config}/harness/entries.json" 2>/dev/null || echo '{}'`),
	)
	if (inputs.workflows) entries.workflows = `${inputs.workflows}/dist/entry.js`
	// The projects entry loads from this file only: Pi loads no package, and `pi/entry.js` of a checkout does not resolve.
	entries.projects = `${inputs.projects}/dist/projects/index.js`
	await sh(
		[
			`mkdir -p ${q(`${config}/harness`)} ${q(`${config}/workflows`)} ${q(`${S}/state`)}`,
			`ln -sfn "\${XDG_CONFIG_HOME:-$HOME/.config}/git" ${q(`${config}/git`)}`,
			write(`${config}/harness/hosts.json`, `${JSON.stringify({ [HOST]: repo })}\n`),
			write(`${config}/harness/entries.json`, `${JSON.stringify(entries, null, "\t")}\n`),
			write(`${config}/workflows/agents.json`, `${JSON.stringify(MODEL)}\n`),
			write(
				ENV,
				[
					`export XDG_STATE_HOME=${q(`${T}/state`)} XDG_CONFIG_HOME=${q(config)} PATH=${q(`${S}/bin`)}:"$PATH"`,
					`export MEMORY_DIR=${q(`${repo}/.optmem`)}`,
					`export EDITOR=${q(`${S}/bin/drive-editor`)}`,
					`export VAULT=${q(vault)}`,
					// The inspect server of the drive, apart from the one of the user on the default port 7501.
					`export HARNESS_INSPECT_PORT=${INSPECT_PORT}`,
					"unset HC_TERMINAL_ID HARNESS_HOST ORDA_HARNESS ORDA_WORKFLOWS ORDA_PROJECTS",
					"",
				].join("\n"),
			),
			`sh ${q(`${top}/tools/pi-agent.sh`)} ${q(`${S}/pi-agent`)} ${q(ENV)}`,
		].join(" && "),
	)
	await sh(
		`. ${q(ENV)} && [ -d ${q(`${repo}/.git`)} ] || { mkdir -p ${q(repo)} && cd ${q(repo)} && git init -q -b main && printf 'print("hello")\\n' > hello.py && git add -A && git commit -qm 'chore: start'; }`,
	)
	// The memory of the agents of the host: the host gives `MEMORY_DIR` to its sessions only when the folder exists,
	// and otherwise they write into the memory of the user. Git does not see the folder.
	const exclude = `${repo}/.git/info/exclude`
	await sh(
		`mkdir -p ${q(`${repo}/.optmem`)} && { grep -qx '.optmem/' ${q(exclude)} 2>/dev/null || printf '.optmem/\\n' >> ${q(exclude)}; }`,
	)

	// The seed is one thread with a received message. The drive loads it before the host starts, because the load needs
	// a stopped host and an empty store, and stamps the message with the time of the load, in `S/seed.json`. A second
	// start in the same `S` finds the store and loads nothing. After the host starts, the drive finds the message by its
	// text.
	const seed = JSON.parse(await sh(`cat ${q(SEED)}`))
	const message = seed.threads[0].messages[0]
	const person = seed.persons.find((p) => p.id === message.from)
	const store = `${S}/state/harness/${HOST}`
	if (!(await ok(`[ -e ${q(`${store}/durable.sqlite`)} ]`))) {
		message.at = Number(await sh("date +%s")) * 1000
		const seedFile = `${S}/seed.json`
		const seedLog = `${S}/seed.log`
		await sh(write(seedFile, `${JSON.stringify(seed, null, "\t")}\n`))
		if (
			!(await ok(
				`. ${q(ENV)} && cd ${q(repo)} && projects --host ${HOST} store load ${q(seedFile)} > ${q(seedLog)} 2>&1`,
			))
		) {
			const lines = await tail(seedLog)
			throw new Stop(`the seed of the store failed: ${lines[0]}`, lines)
		}
	}

	// The host starts with the `harness` of the drive, then the check reaches it as the `workflows` of the drive does.
	const check = `${S}/check.log`
	const workflows = inputs.workflows ? q(inputs.workflows) : `"$(command -v workflows)"`
	if (
		!(await ok(
			[
				`. ${q(ENV)}`,
				`cd ${q(repo)}`,
				`{ harness --host ${HOST} tree > /dev/null && node ${q(`${top}/tools/stack-check.mjs`)} ${workflows} ${HOST}; } > ${q(check)} 2>&1`,
			].join(" && "),
		))
	) {
		const lines = await tail(check)
		throw new Stop(`the stack check failed: ${lines[0]}`, lines)
	}

	// The drive reads the IDs of the seeded message from the store, and finds the message by its text. No command prints
	// the threads, so the drive asks the projects entry of the running host with the client of the projects checkout.
	const read = `${S}/store-read.log`
	const storeRead = `node ${q(`${top}/tools/store-read.mjs`)} ${q(inputs.projects)} ${HOST}`
	const askRead = `node ${q(`${top}/tools/ask-read.mjs`)} ${workflows} ${HOST}`
	if (!(await ok(`${storeRead} > ${q(read)} 2>&1`))) {
		const lines = await tail(read)
		throw new Stop(`the read of the store of ${HOST} failed: ${lines[0]}`, lines)
	}
	const stored = JSON.parse(await sh(`cat ${q(read)}`))
	const seeded = stored.threads.flatMap((thread) => thread.messages).find((m) => m.text === message.text)
	if (!seeded) throw new Stop(`the store of ${HOST} has no seeded message`)

	// The vault of `qa` has the notes that step 8 walks, which follow the structure of the vault. A second start in the
	// same `S` keeps the vault as it is.
	await sh(
		`mkdir -p ${q(vault)} && { [ -e ${q(`${vault}/decisions/_index.md`)} ] || cp -R ${q(`${top}/tests/fixtures/vault`)}/. ${q(vault)}/; }`,
	)

	await serve(repo, args.budget * 60)
	return {
		repo,
		storeRead,
		askRead,
		seeded: { id: seeded.id, thread: seeded.thread, text: message.text, from: person.name, person: person.id },
	}
}

/**
 * Starts `orda qa` in the repository `repo` in `term.py serve` at 120x34, with a deadline in `seconds`, in place of
 * the terminal before, and waits until Orda shows home.
 */
async function serve(repo, seconds) {
	await sh(
		[
			STOP_SERVE,
			`rm -f ${q(SOCK)}`,
			`. ${q(ENV)}`,
			`cd ${q(repo)}`,
			`nohup ${term} serve ${q(SOCK)} 120 34 --deadline ${seconds} -- orda ${HOST} > ${q(`${S}/serve.log`)} 2>&1 < /dev/null &`,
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
}

/** Moves the deadline of the terminal to `seconds` from now, or throws a `Stop` when the server does not take it. */
async function extend(seconds) {
	const answer = await sh(`${term} send --timeout 5 ${q(SOCK)} deadline ${seconds} 2>&1 || true`)
	if (answer !== "ok") throw new Stop(`the deadline of term.py did not move: ${answer.split("\n")[0]}`)
}

/** Whether Orda still runs in the terminal: the server answers a screen, and not `ended <code>`. */
async function running() {
	return await ok(
		`out=$(${term} send --timeout 5 ${q(SOCK)} screen plain 2>/dev/null) && case "$out" in ended*) false;; esac`,
	)
}

/**
 * The pending steps of `steps` to ask again, in order, and the reason why each other pending step is not asked again.
 * A step is asked again only when each step that it needs passed or is also asked again.
 */
function select(steps) {
	const asked = []
	const held = new Map()
	for (const { step, state } of steps) {
		if (state !== "pending") continue
		const blocker = (NEEDS[step] ?? []).find((need) => steps[need - 1].state !== "passed" && !asked.includes(need))
		if (blocker !== undefined) held.set(step, `step ${blocker} is ${steps[blocker - 1].state}`)
		else asked.push(step)
	}
	return { asked, held }
}

/** `steps` where each step of `held` has its reason after its evidence. */
function hold(steps, held) {
	return steps.map((step) =>
		held.has(step.step) ? { ...step, evidence: `${step.evidence}; not asked again: ${held.get(step.step)}` } : step,
	)
}

/** The prompt of the turn of the pending steps `asked`, in an Orda that still ran (`live`) or a new one, in `seconds`. */
function pendingPrompt(asked, live, seconds) {
	const orda = live
		? `Orda still runs at \`${SOCK}\`.`
		: `Orda had ended, so the drive started \`orda ${HOST}\` again at \`${SOCK}\`, at 120x34, on home. The parley of your first turn is still in the store of the host, so home and new show what your first turn left: its envoy, a parley with no agent, or its contract.`
	return [
		"## pending steps",
		"",
		`Your answer left the steps ${asked.join(", ")} of the path pending. Do these steps again now, in order, as \`docs/drive.md\` says. ${orda} The time of this turn: ${Math.floor(seconds / 60)} min.`,
		"",
		"Answer only with this form, with one line for each of these steps, in order, and no other step line. A step with no line stays pending:",
		"",
		"```",
		"## path",
		`${asked[0]} pass: <one line of evidence, with \`screen text\`>`,
		"## findings",
		"1. <what looks wrong>: `<screen text>`",
		"## not tested",
		"- <what, and why>",
		"```",
		"",
		"Each step line is `pass`, `fail` or `pending`. The lines after a step line, up to the next step line or section, are more evidence of that step. An empty section holds `none`.",
	].join("\n")
}

/**
 * The steps of the path after the tester did its pending steps once again, with the findings and not-tested lines of
 * that turn. A failure of that turn is a finding, and the steps then keep their state.
 */
async function again(tester, steps, { repo }) {
	if (!steps.some((step) => step.state === "pending")) return { steps, findings: [], notTested: [] }

	phase("pending")

	const live = await running()
	const { asked, held } = select(steps)
	const kept = hold(steps, held)
	if (asked.length === 0) return { steps: kept, findings: [], notTested: [] }

	const seconds = Math.min(asked.length * STEP_MINUTES, args.budget) * 60
	try {
		if (live) await extend(seconds)
		else await serve(repo, seconds)
		const turn = parsePath(await ask(tester, "pending", pendingPrompt(asked, live, seconds)), asked)
		const answered = new Map(turn.steps.map((step) => [step.step, step]))
		return {
			steps: kept.map((step) => {
				const next = answered.get(step.step)
				return next ? { ...step, state: next.state, evidence: next.evidence } : step
			}),
			findings: turn.findings,
			notTested: turn.notTested,
		}
	} catch (error) {
		return { steps: kept, findings: [turnFinding("pending", error)], notTested: [] }
	}
}

/** The finding of the failure `error` of the later turn `turn` of the tester. Any other error is thrown again. */
function turnFinding(turn, error) {
	if (error instanceof Failed) return `the ${turn} turn of the tester failed: ${error.detail}`
	if (error instanceof Form) return `the ${turn} turn of the tester does not follow the form: ${error.message}`
	if (error instanceof Stop) return `the ${turn} turn did not start: ${error.message}`
	throw error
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

/** The path in the answer `answer` on each step, or a `Stop` when the answer does not follow the form. */
function parseOrStop(answer) {
	try {
		return parsePath(answer, STEPS)
	} catch (error) {
		if (!(error instanceof Form)) throw error
		throw new Stop(`the answer of the tester does not follow the form: ${error.message}`)
	}
}

/**
 * Runs the tester on the path in the host with the repository `repo`, the store tools `storeRead` and `askRead`,
 * and the seeded message `seeded`, then once
 * again on the pending steps, then on the contract when there is one, and returns its steps and findings.
 */
async function test({ contract, commits }, started) {
	const { repo, storeRead, askRead, seeded } = started
	phase("path")

	const facts = [
		`- The environment file: \`${ENV}\`.`,
		`- The host: \`${HOST}\`, with the repository \`${repo}\`.`,
		`- The socket \`${SOCK}\`, where the drive already runs \`orda ${HOST}\` at 120x34. Its folder \`${T}\` takes the socket of another \`serve\`.`,
		`- The state folder: \`${T}/state\` (\`$XDG_STATE_HOME\`).`,
		`- The seeded message: thread \`${seeded.thread}\`, message \`${seeded.id}\`, from ${seeded.from} (person ${seeded.person}): \`${seeded.text}\`.`,
		`- The store tools, in a shell that sources the environment file: \`<store read>\` is \`${storeRead}\`, and \`<ask read>\` is \`${askRead}\`.`,
		`- The log of the fake \`open\`: \`${S}/open.log\`.`,
		`- The path: \`${top}/docs/drive.md\`. The terminal tool: \`${top}/tools/term.py\`.`,
		`- The commits under test: ${Object.entries(commits).map(([name, commit]) => `${name} ${commit}`).join(", ")}.`,
		`- The time of the drive: ${args.budget} min.`,
	].join("\n")
	const tester = session("tester")
	const first = await ask(tester, "path", prompts.drive({ drive: facts, steps: String(titles.length) }))
	const path = parseOrStop(first)
	const second = await again(tester, path.steps, started)
	const findings = [...path.findings, ...second.findings]
	const notTested = [...path.notTested, ...second.notTested]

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
			findings.push(turnFinding("contract", error))
		}
	}

	return { steps: second.steps, findings, notTested }
}

/** The answer of the tester with the commits under test, or the failure that ended the drive before it. */
async function drive() {
	let commits = {}
	try {
		const inputs = await resolve()
		commits = inputs.commits
		await build(inputs)
		const started = await start(inputs)
		return { commits, answer: await test(inputs, started) }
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

	const steps =
		answer?.steps ?? STEPS.map((step) => ({ step, title: titles[step - 1], state: "failed", evidence: "not reached" }))
	const findings = answer?.findings ?? []
	const counts = { passed: 0, failed: 0, pending: 0 }
	for (const step of steps) counts[step.state] += 1
	const status = counts.passed === steps.length ? "passed" : "failed"
	verdict = { commits, answer, failure, steps, findings, counts, status }
} finally {
	answers = await end(verdict?.status === "passed")
}

const { commits, answer, failure, steps, findings, counts, status } = verdict
const MARKS = { passed: "✓", failed: "✗", pending: "○" }
const report = [
	`drive ${counts.passed} passed · ${counts.failed} failed · ${counts.pending} pending · orda ${commits.orda ?? "not built"} · script ${SCRIPT} · host ${HOST}`,
	...steps.map((step) => `${MARKS[step.state]} ${step.step}  ${step.title}: ${step.evidence}`),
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
