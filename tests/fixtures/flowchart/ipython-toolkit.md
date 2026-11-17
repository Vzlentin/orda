```mermaid
flowchart LR
  agent[the agent] -->|write, edit| files[code, docs, config]
  agent -->|bash| commands[commands, tests and searches]
  agent -->|ipython| kernel[data in memory]
  inputs[data files] -->|hs.charge| kernel
  kernel -->|hs.sauve| results[computed data: json, jsonl, csv, xlsx]
```
