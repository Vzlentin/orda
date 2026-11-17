```mermaid
flowchart LR
  F["a child finishes<br/>(subtree quiet)"] --> H["host: take the unread answers<br/>of the parent, mark them read"]
  H -->|"the parent is a child in the host"| C["input to the parent:<br/>a new turn when idle,<br/>a follow-up when busy"]
  H -->|"the parent is a Pi session"| Q["the reply to the open<br/>request of the extension"]
```
