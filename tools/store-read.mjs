// The read of the store of a drive: `node store-read.mjs <project.sqlite>` opens the store of a harness project
// read-only, also while its host runs, and prints its persons and its threads as one JSON line:
// `{ persons: [{ id, name }], threads: [{ id, topic, persons: [<person id>], messages: [{ id, thread, person, state, text }] }] }`.
// The person of a message of the user is null.
import { DatabaseSync } from "node:sqlite"

const [file] = process.argv.slice(2)

try {
	if (file === undefined) throw new Error("usage: node store-read.mjs <project.sqlite>")
	const db = new DatabaseSync(file, { readOnly: true })
	try {
		const persons = db.prepare("SELECT id, name FROM person ORDER BY id").all()
		const members = db.prepare("SELECT thread, person FROM thread_person ORDER BY rowid").all()
		const messages = db.prepare("SELECT id, thread, person, state, text FROM message ORDER BY id").all()
		const threads = db
			.prepare("SELECT id, topic FROM thread ORDER BY id")
			.all()
			.map(({ id, topic }) => ({
				id,
				topic,
				persons: members.filter((m) => m.thread === id).map((m) => m.person),
				messages: messages.filter((m) => m.thread === id),
			}))
		process.stdout.write(`${JSON.stringify({ persons, threads })}\n`)
	} finally {
		db.close()
	}
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
