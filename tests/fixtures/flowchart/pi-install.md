```mermaid
flowchart LR
  P[pi install npm:@vzlentin/pi-workflows] --> N
  subgraph N[~/.pi/agent/npm: one npm folder, in your home]
    PW[pi-workflows] --> W[workflows]
    PW --> PA[pi-agents]
    PA --> H[harness]
    W --> H
    B[node_modules/.bin: workflows, harness]
  end
  N --> U[pi update --extensions updates all of it]
```
