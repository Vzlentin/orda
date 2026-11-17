```mermaid
flowchart TB
  rec[record.md in the vault] --> render[render.mjs]
  theme[Pi system colors, else the terminal theme] --> render
  mods[marked, highlight.js, Pele: from Pi, else global npm] --> render
  render --> page[one HTML page with the record inside]
  page --> radius[Radius: Copy]
  page --> claude[Claude artifact: database]
  page --> local[tmp and open: Copy]
```
