/**
 * The agent sender: it sends a message to the project agent of a project, as an `input` request of the harness client.
 * Tests pass a fake sender.
 */
import { randomUUID } from "node:crypto";
import { request } from "@vzlentin/harness/client";
import { AGENT_HANDLE } from "@vzlentin/harness/protocol";

export type AgentSender = {
	/**
	 * Sends `message` to the project agent of `project`, which starts a turn, or follows the turn that runs. It starts
	 * the host of the project when none runs, and throws when the host refuses the input.
	 */
	readonly send: (project: string, message: string) => Promise<void>;
};

export const agentSender: AgentSender = {
	send: async (project, message) => {
		await request(
			{ type: "input", requestId: randomUUID(), message, followUp: true, handle: AGENT_HANDLE },
			{ start: true, project },
		);
	},
};
