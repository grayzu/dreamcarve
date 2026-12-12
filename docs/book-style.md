# Writing the user book

How to write a page of `docs/book`. It applies to every page under
**Get started**, **Guide**, **Concepts** and **Reference**; Contributing
pages follow the voice rules only. Terms follow `CONTEXT.md`.

## The four parts

| Part | Folder | A page answers | Example |
| --- | --- | --- | --- |
| **Get started** | `quick-start/` | "Show me one whole job, start to finish." | Carve a sign |
| **Guide** | `user-guide/` | "How do I do this task?" | Add tabs to a part |
| **Concepts** | `concepts/` | "Why does it work this way?" | Shapes, holes and islands |
| **Reference** | `reference/` | "What exactly does this setting, message or command do?" | Profile settings |

Put each fact in one part. A guide page says what to do and links to
Concepts for the why and to Reference for every option. A concept page
explains and links to the guide pages where you act on it. A reference
page lists, and never teaches.

Three reference pages stay in `user-guide/` (`project-file.md`,
`warnings.md`, `keyboard.md`): the app and the tests open them by path.
mdBook does not care which folder a page is in; `SUMMARY.md` lists them
under Reference.

## Voice

- Speak to the reader ("you"), in the present tense.
- Steps are commands: "Click **Add**." Say what to do before why.
- **US spelling**: color, center, gray, counterclockwise, modeler. The
  word list the app's string guard uses is in
  `crates/dc-app/src/test_support.rs`.
- Average under 20 words a sentence. Split any sentence over 25. One idea
  a sentence, four sentences a paragraph at most.
- Prefer verbs to nouns: "DreamCarve checks the program", not "the
  program is subject to a check".
- Say what to do, not what DreamCarve does not do. A list of what it does
  not do goes once, in the reference page's **Limits**.

## The window first

1. **The window is the story.** Every task is told in the app, with a
   picture for each step that changes the window. Most users never open
   a terminal.
2. **One command-line block, at the end.** A guide page ends with "From
   the command line": a table of app actions and their commands, and a
   link to the [command-line reference](book/src/reference/command-line.md).
   A quick start ends with the same job as commands, inside a collapsed
   `<details>` block. Never interleave the two routes.
3. **When only one route exists, say so once**, where the reader needs
   it: "This is only on the command line." or "No command adds an
   operation: add it in the app."
4. **No pasted output** in guidance, except a line the reader must
   compare with their own.

The book uses no mdBook preprocessor for tabs (the maintainer's
decision, 2026-12-13): the window is the page's main text, and the
command-line route is one self-contained block at the end.

## Formatting

- **Controls**: bold, exactly as on screen: **Export G-code**, **Max
  depth**. Menus with ▸: **File ▸ Save**.
- **Keys** as written on the key: Ctrl S (⌘S on macOS).
- **Messages** the app shows: in italics, *No problems*.
- **What the reader types**: in code: type `12`.
- **Values**: a number, a space, the unit: 12 mm, 1500 mm/min, 18000 RPM,
  60°. Inches after millimeters at first use: 6.35 mm (1/4 in). Give the
  value the reader needs; ranges go to Reference.
- **Tables**: for values to type, or a choice of up to four options. At
  most eight rows in guidance. A table is never the main content of a
  guide or concept page.
- **Warnings**: only for harm to a person, the machine, the bit or the
  work. Say the danger and what to do:

  > **Warning:** Touch the V-bit's tip off gently. A tip set too low cuts
  > every groove too deep.

  No "Note:" blocks; put the sentence in the text.
- **Links**: link a term at its first use on a page. Link to a heading,
  never to "below".
- **Pictures**: one for each numbered step that changes the window, made
  by `dreamcarve-app`'s `tests/book.rs`, never by hand. Alt text says what
  the picture shows. A picture still to be taken is a comment:
  `<!-- TODO(v0.7.1 pictures): what it shows -->`.
- **Diagrams** on concept pages: one small picture where words alone are
  slow. Until it is drawn, describe it in a `<!-- TODO(diagram): … -->`
  comment.
- **Doubts**: a fact you could not confirm in this build gets
  `<!-- CHECK: … -->`. Never guess.

## Never in guidance or concepts

These belong in Reference, or nowhere:

- file keys and JSON;
- problem ids (`depth_past_stock`): describe the message in words;
- command output, beyond one line to compare;
- measured tolerances, timings and test results;
- claims about the test suite (the Get started index says it once);
- history: versions, format numbers, "before", "now", "as built",
  phases, slices, issue numbers, dates, ADRs, spec capabilities;
- how the code works inside: cells, samples, budgets, functions;
- other products' names, and any comparison with them. Naming a program
  whose file you import, or that exports a file for you, is fine;
- the internal safety ids (S1, S19). Cite a safety rule by its public
  number, as [Safety rules](book/src/reference/safety-rules.md) numbers it.

Reference keeps ids, keys, ranges and measured figures, with what they
were measured on. It still has no history and no pasted output.

## Safety

In guidance, say the rule in plain words and link to the safety page:
"DreamCarve never cuts below the stock bottom by more than the
through-cut allowance." In Reference, cite it as "rule 1". DreamCarve
never guesses a thickness, a depth, a feed or a speed: say that once on a
page where it matters, not on every page.

## Word targets

| Page | Words |
| --- | --- |
| Quick start | 800–1,500 (the first drawing quick start may be longer) |
| Guide page | 600–900; 1,500 at most |
| Concept page | 600–900 |
| Reference page | no cap, but no repetition |

## Templates

### Quick start

```markdown
# <Make a thing>

<What you make, in two or three sentences, and how long it takes.>
<Picture of the result.>

## What you need
The app; the files, with links; stock, bits, machine. Common sizes only.

## 1. <Window step>          (one picture per step)
…
## N. Export
## N+1. Cut                  (the machine checklist; link to Safety)
## Next steps                (three links)

## From the command line
<details><summary>The same job with dreamcarve</summary>

Tested steps (`doc-test` markers), one line of explanation each.

</details>
```

Leave a blank line after `<summary>` and before `</details>`, so mdBook
renders the fenced blocks inside.

### Guide page (a task)

```markdown
# <Task, or the operation's name>

<One or two sentences: what it does, and when to use it.>
<Picture: the editor and the result.>

## Add one / Do it
1. Select <the shapes or models> on the Design step.
2. On the Operations step, click **Add ▸ <Operation>**.
3. Set **<required field>**.

## Settings that matter
- **<Label>**: what it changes, and when to change it. (3–6 bullets)

## <One section per decision the reader must make>

## Check it
What the Viewport, the status bar and Simulate show; common messages,
in words.

## From the command line
| In the app | Command |
One line on how to add it to the project file, and a link to its
reference page.
```

### Concept page

```markdown
# <The idea, as a noun phrase>

<Two or three sentences: what this is and why you need it.>

## <One section per part of the idea>
Plain explanation, with one example in common sizes.
<!-- TODO(diagram): … --> where a picture would help.

## What it means for you
Three to five bullets, each linking to the guide page where you act.

## See also
Guide pages and reference pages.
```

### Operation reference page

```markdown
# <Operation> settings

What the operation is: one line, linking to its guide page.

## Settings
| App label | File key | Default | Values | Notes |

## In the project file
One complete JSON example.

## How it cuts
Ordering, entry, formulas.

## Rules and limits

## Measured accuracy
Figures, with what they were measured on.

## Messages
| Code | Kind | Means |   (linked to Messages)

## Safety rules that apply
```
