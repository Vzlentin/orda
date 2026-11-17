---
type: decision
description: enter on a note opens it, and esc goes back one note.
---
# Walk

tab selects a link, enter follows it, and esc goes back one note. B folds the index.

```mermaid
flowchart LR
  agent[the agent] -->|write, edit| files[code, docs, config]
  agent -->|bash| commands[commands, tests and searches]
  agent -->|ipython| kernel[data in memory]
  inputs[data files] -->|hs.charge| kernel
  kernel -->|hs.sauve| results[computed data: json, jsonl, csv, xlsx]
```

Back to [[decisions/knowledge]].
