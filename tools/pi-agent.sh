#!/bin/sh
# The Pi agent folder of a drive: `pi-agent.sh <folder> <env file>` makes <folder> from the agent folder of the user
# (`$PI_CODING_AGENT_DIR`, default `~/.pi/agent`), and appends `export PI_CODING_AGENT_DIR=<folder>` to <env file>.
#
# The folder links the credentials, the models and the extensions of the user, and never copies them: `auth.json`,
# `models.json`, `models-store.json` and `extensions/`. A link to a file that the user does not have is kept. Its
# `settings.json` is the settings of the user with no packages, so that Pi loads no installed harness or workflows, and
# with the todo classifier `openrouter/typesafe/jev-1.14`, so that the host of the drive classifies the todos.
set -eu

folder=$1
env_file=$2
user=${PI_CODING_AGENT_DIR:-$HOME/.pi/agent}

mkdir -p "$folder"
for name in auth.json models.json models-store.json extensions; do
	ln -sfn "$user/$name" "$folder/$name"
done
node -e '
const fs = require("node:fs")
let settings = {}
try {
	settings = JSON.parse(fs.readFileSync(process.argv[1], "utf8"))
} catch (error) {
	if (error.code !== "ENOENT") throw error
}
fs.writeFileSync(process.argv[2], `${JSON.stringify({ ...settings, packages: [], todoClassifier: "openrouter/typesafe/jev-1.14" }, null, "\t")}\n`)
' "$user/settings.json" "$folder/settings.json"
printf "export PI_CODING_AGENT_DIR='%s'\n" "$folder" >> "$env_file"
