// The read of the store of a drive: `node store-read.mjs <projects> <host>` takes the harness client of the projects
// package of <projects> (a checkout), asks the projects entry of the running host <host> for its persons, its threads
// and the messages of each thread, checks each reply with the schemas of that package, and prints them as one JSON line:
// `{ persons: [{ id, name }], threads: [{ id, topic, persons: [<person id>], messages: [{ id, thread, person, state, text }] }] }`.
// The person of a message of the user is null.
import { join } from "node:path"
import { pathToFileURL } from "node:url"
import { connectHost } from "./host-client.mjs"

const [from, host] = process.argv.slice(2)

try {
	if (from === undefined || host === undefined) throw new Error("usage: node store-read.mjs <projects> <host>")
	const { dir, client } = await connectHost(from, "@vzlentin/projects", host)
	try {
		const protocol = (name) => import(pathToFileURL(join(dir, `dist/protocol/${name}.js`)).href)
		const { replyOf } = await protocol("requests")
		const { PersonList, ThreadList, ThreadMessages } = await protocol("project")
		const read = async (schema, request) =>
			replyOf(schema, await client.requestEntry(request), `${request.type} ${request.action}`)

		const { persons } = await read(PersonList, { type: "person", action: "list" })
		const { threads } = await read(ThreadList, { type: "thread", action: "list" })
		const out = []
		for (const thread of threads) {
			const { messages } = await read(ThreadMessages, { type: "thread", action: "read", id: thread.id })
			out.push({
				id: thread.id,
				topic: thread.topic,
				persons: thread.persons,
				messages: messages.map((m) => ({
					id: m.id,
					thread: m.thread,
					person: m.from === "user" ? null : m.from,
					state: m.state,
					text: m.text,
				})),
			})
		}
		const list = persons.map(({ id, name }) => ({ id, name }))
		process.stdout.write(`${JSON.stringify({ persons: list, threads: out })}\n`)
	} finally {
		client.close()
	}
} catch (error) {
	console.error(String(error?.message ?? error))
	process.exitCode = 1
}
