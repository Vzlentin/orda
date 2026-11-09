/** The Git commands of the merge, as child processes. */
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { Type } from "typebox";
import { Value } from "typebox/value";

const execGit = promisify(execFile);

/** The rejection of a Git command that printed a message on stderr. */
const GitFailure = Type.Object({ stderr: Type.String({ pattern: "\\S" }) });

/**
 * Runs `git <args>` in `cwd`, and gives its stdout with no white space at the start or the end. A command that fails
 * with a message throws one line: `git <args>: `, then its stderr lines with no `hint:` lines, joined by a space. Any
 * other failure, such as a `cwd` that does not exist, throws its own error.
 */
export async function git(cwd: string, ...args: string[]): Promise<string> {
	try {
		const { stdout } = await execGit("git", args, { cwd, encoding: "utf8" });

		return stdout.trim();
	} catch (cause) {
		if (!Value.Check(GitFailure, cause)) throw cause;

		const lines = cause.stderr
			.split("\n")
			.map((line) => line.trim())
			.filter((line) => line !== "" && !line.startsWith("hint:"));

		throw new Error(`git ${args.join(" ")}: ${lines.join(" ")}`, { cause });
	}
}
