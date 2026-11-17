```mermaid
sequenceDiagram
  participant A as Agent
  participant R as Record in the vault
  participant P as Page
  participant U as You
  A->>R: write terms and calls
  A->>P: render, publish
  A->>P: download, compare with the file
  U->>P: read, tap, write your words
  alt Pi with Radius, or /tmp
    U->>A: Copy, then paste the line
  else Claude Code
    P->>A: page database, or Send
  end
  A->>R: settle, with your words
```
