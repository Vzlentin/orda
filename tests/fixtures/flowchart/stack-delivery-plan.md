```mermaid
flowchart LR
    I[idea] --> S{size}
    S -- small fix --> P[Pi session, commit on the branch]
    S -- one behavior, testable --> W[workflow ship -> branch -> PR]
    S -- several items --> C[workflow campaign -> one branch -> PR]
    S -- open design --> D[parley -> contract in the vault]
```
