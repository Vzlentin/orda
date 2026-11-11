# show-me

Use this file to draw one view: a plain-text sketch that Orda prints line for line in a fixed-width font. The view helps the user see the point of the current question.

## Arguments

- `columns`: the largest width of a line of the view.
- `rows`: the number of lines that Orda can show.

They come in a line of your task or of a message: `view: <columns>x<rows>`.

## Rules

- Write plain text only: no Markdown, no code fence, no Mermaid and no page.
- No line is wider than `columns`. A box character takes 1 column. A wide character, such as an emoji or a CJK character, takes 2 columns.
- Pick the smallest view that makes the key point clear. Keep only the calls, files, states and boundaries that answer the current question.
- On a wide view, put the states or the options side by side, with more detail. Under 60 columns, stack them, and keep one idea.
- Leave room for the text that comes with the view, such as the question and the options.
- Never pad a view to fill the room.
- The fences of this file are not part of a view. Do not copy them.

## Views

Use one view, or two when they make the point together. Do not use all of them.

Logic or an algorithm, as pseudocode:

```text
on(save)
  if content is unchanged
    return cached result
  write new content
```

Runtime control flow, as a call tree:

```text
submitForm
  createSession
    launchAgent
  navigateToSession
```

UI structure, as a component tree:

```text
<SessionPage>
  useSessionEvents()
  <SessionToolbar>
    <RunSkillButton>
```

File responsibility, as a shallow file tree:

```text
src/
├── commands/    parses user actions
├── sessions/    owns session state
└── transport/   sends API requests
```

What changes in a shape that exists, as a diff:

```text
 submitForm
   createSession
+    expandSkillMention
     launchAgent
```

The whole block, when most of it is new, or when the order or the owner is the point:

```text
fn expand(command: &str) -> String {
    format!("use the {} skill", &command[1..])
}
```

A flow, as boxes and lines:

```text
┌──────┐   send   ┌──────┐   spawn   ┌───────┐
│ Orda │ ───────▶ │ host │ ────────▶ │ agent │
└──────┘          └──────┘           └───────┘
```

A screen, as a mock:

```text
parley  map shades                 needs you
1  your chain     ████
2  a workflow     ▒▒▒▒
3  an agent       ░░░░
```

Two states, side by side:

```text
today                  with the change
campaign ── ship       campaign ── ship
  shade 4    shade 3     shade 2    shade 1
```
