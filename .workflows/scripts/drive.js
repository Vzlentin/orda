// The drive of Orda: a tester session drives a release build of Orda in a terminal of `tools/term.py`, as a user does,
// along the path of `docs/drive.md`, and reports each step with the screen text as evidence. `--repo` is the Orda
// checkout under test (default: the checkout of the start), `--harness` and `--workflows` are checkouts to drive in
// place of the commands on `PATH`, and `--contract` is a drive contract that the tester also tries. The drive keeps its
// state in `/tmp/drive-<run>`, runs the project `qa` there, and removes the folder only when every step passes.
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
const S = `/tmp/drive-${runId}`
const ENV = `${S}/env.sh`
const SOCK = `${S}/term.sock`
const MODEL = { "*": { model: "claude-pool/claude-sonnet-5-5", thinking: "medium" } }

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

/** A failure that ends the drive before or during the tester, with the lines of the report that explain it. */
function stop(reason, lines = []) {
	const error = new Error(reason)
	error.lines = lines
	return error
}

/** The step lines, findings and not-tested lines of an answer of the tester. */
function parse(answer) {
	const found = {}
	const findings = []
	const notTested = []
	let section = ""

	for (const raw of String(answer).split("\n")) {
		const line = raw.trim()
		if (line.startsWith("```")) continue
		const head = /^##\s+(.*)$/.exec(line)
		if (head) {
			section = head[1].trim().toLowerCase()
			continue
		}
		if (line === "" || line.toLowerCase() === "none") continue
		if (section === "path") {
			const step = /^(\d+) (pass|fail): (.*)$/.exec(line)
			if (step && !(step[1] in found)) found[step[1]] = { pass: step[2] === "pass", evidence: step[3] }
		} else if (section === "findings") findings.push(line)
		else if (section === "not tested") notTested.push(line)
	}

	return { found, findings, notTested }
}

const top = await sh(["git", "rev-parse", "--show-toplevel"])
const term = `uv run -q ${q(`${top}/tools/term.py`)}`
const titles = (await sh(`grep -E '^[0-9]+\\. ' ${q(`${top}/docs/drive.md`)}`))
	.split("\n")
	.map((line) => line.replace(/^\d+\.\s+/, "").replace(/\.$/, ""))
const PID = q(`${S}/serve.pid`)
const STOP_SERVE = `if [ -f ${PID} ]; then p=$(cat ${PID}); kill -TERM $p 2>/dev/null; i=0; while kill -0 $p 2>/dev/null && [ $i -lt 20 ]; do sleep 0.1; i=$((i+1)); done; kill -KILL $p 2>/dev/null; fi`

/** The last lines of the log file `file`, as lines of the report. */
async function tail(file) {
	return (await sh(`tail -n 30 ${q(file)} 2>&1 || true`)).split("\n")
}

/** The Git top level of the checkout `path` of the option `name`, or a failure when `path` is not one. */
async function checkout(name, path) {
	try {
		return await sh(`cd ${q(path)} && t=$(git rev-parse --show-toplevel) && [ "$t" = "$(pwd -P)" ] && echo "$t"`)
	} catch {
		throw stop(`--${name} ${path} is not the top level of a Git repository`)
	}
}

/**
 * The checked arguments: the absolute checkouts, the text of the contract, and the commit of each checkout in
 * `commits`, with `PATH` for `harness` and `workflows` when the drive takes them from `PATH`.
 */
async function resolve() {
	if (typeof args.budget !== "number" || !Number.isFinite(args.budget) || args.budget <= 0) {
		throw stop(`--budget ${args.budget} is not a number of minutes above 0`)
	}
	const checkouts = {
		repo: args.repo ? await checkout("repo", args.repo) : top,
		harness: args.harness ? await checkout("harness", args.harness) : undefined,
		workflows: args.workflows ? await checkout("workflows", args.workflows) : undefined,
		contract: args.contract ? await sh(`cat ${q(args.contract)}`) : "",
	}
	const commits = { orda: await sh(`git -C ${q(checkouts.repo)} rev-parse --short HEAD`) }
	for (const name of ["harness", "workflows"]) {
		commits[name] = checkouts[name] ? await sh(`git -C ${q(checkouts[name])} rev-parse --short HEAD`) : "PATH"
	}
	return { ...checkouts, commits }
}

/** Builds each checkout, and writes the programs of `$S/bin`. */
async function build(checkouts) {
	phase("build")

	await sh(`mkdir -p ${q(`${S}/bin`)}`)
	const builds = [{ name: "orda", dir: checkouts.repo, cmd: "cargo build --release" }]
	for (const name of ["harness", "workflows"]) {
		if (checkouts[name]) builds.push({ name, dir: checkouts[name], cmd: "{ [ -d node_modules ] || npm ci; } && npm run build" })
	}
	for (const { name, dir, cmd } of builds) {
		const file = `${S}/build-${name}.log`
		log(`build ${name}`)
		if (!(await ok(`cd ${q(dir)} && { ${cmd}; } > ${q(file)} 2>&1`))) {
			throw stop(`the build of ${name} failed`, await tail(file))
		}
	}

	await sh(write(`${S}/bin/orda`, script(`exec ${q(`${checkouts.repo}/target/release/orda`)} "$@"`), { exec: true }))
	for (const name of ["harness", "workflows"]) {
		if (checkouts[name]) {
			await sh(write(`${S}/bin/${name}`, script(`exec node ${q(`${checkouts[name]}/dist/cli.js`)} "$@"`), { exec: true }))
		}
	}
	for (const name of ["open", "xdg-open"]) {
		await sh(write(`${S}/bin/${name}`, script(`printf '%s\\n' "$*" >> ${q(`${S}/open.log`)}`), { exec: true }))
	}
}

/** Makes the state of the project, starts Orda in `term.py serve`, and waits until Orda shows home. */
async function start(checkouts) {
	phase("start")

	const config = `${S}/config`
	const entries = JSON.parse(
		await sh(`cat "\${XDG_CONFIG_HOME:-$HOME/.config}/harness/entries.json" 2>/dev/null || echo '{}'`),
	)
	if (checkouts.workflows) entries.workflows = `${checkouts.workflows}/dist/entry.js`
	await sh(
		[
			`mkdir -p ${q(`${config}/harness`)} ${q(`${config}/workflows`)} ${q(`${S}/state`)}`,
			`ln -sfn "\${XDG_CONFIG_HOME:-$HOME/.config}/git" ${q(`${config}/git`)}`,
			write(`${config}/harness/projects.json`, `${JSON.stringify({ [PROJECT]: `${S}/repo` })}\n`),
			write(`${config}/harness/entries.json`, `${JSON.stringify(entries, null, "\t")}\n`),
			write(`${config}/workflows/agents.json`, `${JSON.stringify(MODEL)}\n`),
			write(
				ENV,
				[
					`export XDG_STATE_HOME=${q(`${S}/state`)} XDG_CONFIG_HOME=${q(config)} PATH=${q(`${S}/bin`)}:"$PATH"`,
					"unset HC_TERMINAL_ID HARNESS_PROJECT ORDA_HARNESS ORDA_WORKFLOWS",
					"",
				].join("\n"),
			),
		].join(" && "),
	)
	await sh(
		`. ${q(ENV)} && [ -d ${q(`${S}/repo/.git`)} ] || { mkdir -p ${q(`${S}/repo`)} && cd ${q(`${S}/repo`)} && git init -q -b main && printf 'print("hello")\\n' > hello.py && git add -A && git commit -qm 'chore: start'; }`,
	)

	await sh(
		[
			STOP_SERVE,
			`. ${q(ENV)}`,
			`cd ${q(`${S}/repo`)}`,
			`nohup ${term} serve ${q(SOCK)} 120 34 --deadline ${args.budget * 60} -- orda ${PROJECT} > ${q(`${S}/serve.log`)} 2>&1 < /dev/null &`,
			`echo $! > ${PID}`,
		].join("\n"),
	)
	if (!(await ok(`i=0; while [ ! -S ${q(SOCK)} ] && [ $i -lt 120 ]; do sleep 1; i=$((i+1)); done; [ -S ${q(SOCK)} ]`))) {
		throw stop("the socket of term.py did not come in 120 s", await tail(`${S}/serve.log`))
	}
	const seen = await sh(`${term} send ${q(SOCK)} wait 60 'tab library' 2>&1 || true`)
	if (seen !== "seen") {
		const screen = await sh(`${term} send ${q(SOCK)} screen plain 2>&1 || true`)
		throw stop(`Orda did not show home in 60 s: ${seen.split("\n")[0]}`, screen.split("\n"))
	}
}

/** Runs the tester on the path, then on the contract when there is one, and returns the step lines with the findings. */
async function test({ contract, commits }) {
	phase("path")

	const facts = [
		`- The environment file: \`${ENV}\`.`,
		`- The project: \`${PROJECT}\`, with the repository \`${S}/repo\`.`,
		`- The socket \`${SOCK}\`, where the drive already runs \`orda ${PROJECT}\` at 120x34. Its folder \`${S}\` takes the socket of another \`serve\`.`,
		`- The state folder: \`${S}/state\` (\`$XDG_STATE_HOME\`).`,
		`- The log of the fake \`open\`: \`${S}/open.log\`.`,
		`- The path: \`${top}/docs/drive.md\`. The terminal tool: \`${top}/tools/term.py\`.`,
		`- The commits under test: ${Object.entries(commits).map(([name, commit]) => `${name} ${commit}`).join(", ")}.`,
		`- The time of the drive: ${args.budget} min.`,
	].join("\n")
	const tester = session("tester")
	const path = parse(await tester.ask(prompts.drive({ drive: facts })))
	const findings = [...path.findings]
	const notTested = [...path.notTested]

	if (contract) {
		phase("contract")

		const turn = parse(
			await tester.ask(
				`## drive contract\n\n${contract}\n\nIn the same Orda, try each thing that this contract says a user can do. Answer with the same form: give the 9 step lines of your first answer again, and the findings and the not tested lines of this contract.`,
			),
		)
		findings.push(...turn.findings)
		notTested.push(...turn.notTested)
	}

	return { found: path.found, findings, notTested }
}

/** The phases of the drive, in order, and their answer with the commits under test. */
async function drive() {
	let checkouts
	try {
		checkouts = await resolve()
		await build(checkouts)
		await start(checkouts)
		return { ...(await test(checkouts)), commits: checkouts.commits }
	} catch (error) {
		return notReached(error, checkouts?.commits ?? {})
	}
}

/** The answer of a drive that `error` ended before the tester answered: every step not reached. */
function notReached(error, commits) {
	const found = {}
	titles.forEach((_, index) => {
		found[index + 1] = { pass: false, evidence: `not reached: ${error.message.split("\n")[0]}` }
	})
	return { found, findings: [], notTested: [], lines: error.lines ?? [], commits }
}

/** Stops Orda and every process of the drive, and removes the state folder when the drive passed. */
async function end(passed) {
	await ok(
		[
			`[ -S ${q(SOCK)} ] && ${term} send --timeout 5 ${q(SOCK)} quit > /dev/null 2>&1`,
			STOP_SERVE,
			`if [ -d ${q(S)} ]; then`,
			`  targets=""`,
			`  for p in $(lsof -t +D "$(cd ${q(S)} && pwd -P)" 2>/dev/null | sort -u); do`,
			`    [ "$p" = "$$" ] && continue`,
			`    if [ "$(ps -o pgid= -p "$p" | tr -d ' ')" = "$p" ]; then targets="$targets -$p"; else targets="$targets $p"; fi`,
			`  done`,
			`  if [ -n "$targets" ]; then kill -TERM -- $targets 2>/dev/null; sleep 3; kill -KILL -- $targets 2>/dev/null; fi`,
			`fi`,
			`if [ ${passed ? 1 : 0} = 1 ]; then case ${q(S)} in /tmp/drive-*) rm -rf ${q(S)} ;; esac; fi`,
			`true`,
		].join("\n"),
	)
}

let result

try {
	const answer = await drive()

	phase("report")

	const steps = titles.map((title, index) => {
		const step = answer.found[index + 1] ?? { pass: false, evidence: "no line in the answer of the tester" }
		return { step: index + 1, title, pass: step.pass, evidence: step.evidence }
	})
	const passed = steps.filter((step) => step.pass).length
	const status = passed === steps.length ? "passed" : "failed"
	const report = [
		`drive ${passed} of ${steps.length} · orda ${answer.commits.orda ?? "not built"} · project ${PROJECT}`,
		...steps.map((step) => `${step.pass ? "✓" : "✗"} ${step.step}  ${step.title}: ${step.evidence}`),
		...answer.findings,
		...(status === "failed" ? [`state ${S}`, ...(answer.lines ?? [])] : []),
	]
	result = { status, steps, findings: answer.findings, notTested: answer.notTested, state: S, commits: answer.commits, report }
} finally {
	await end(result?.status === "passed")
}

return result
