# qw — quick workflow

[![build and test](https://github.com/nardjay/qw/actions/workflows/build.yml/badge.svg)](https://github.com/nardjay/qw/actions/workflows/build.yml)

![the qw playground](docs-playground.png)

**qw** (quick workflow) is a strict, beginner-friendly language that translates to real Rust.
The name is the promise: quick to type (2 letters, home row), quick to workflow —
write a tiny script, run it, get real compiled Rust underneath.
You write a forgiving-looking script in a `.qw` file; qw checks it strictly (typos
and type mix-ups are refused, never guessed — and it reports every mistake it
can find in one pass, not just the first) and produces real Rust code.

> **Status: v0.8.0 — early, public, Windows-first, looking for testers.**
> Windows is where everything has been tested. macOS/Linux builds are
> supported at the source level (the window opener and default-browser
> fallbacks are cross-platform), but untested by real users. Try it, break
> it, and report what happens — that is exactly what a 0.x release wants.
>
> Security posture: see [SECURITY.md](SECURITY.md). Short version: qw runs
> the code you give it, with your user's permissions, locally only.

## Where everything lives

```
<wherever you cloned qw>\
├── qw.bat              ← double-click this for a quick demo (Windows)
├── test.bat            ← double-click to check that qw is healthy (Windows)
├── src\main.rs         ← the translator itself (Rust) — edit only to change the LANGUAGE
├── src\play.rs         ← the playground window (code box + Run button)
├── src\prelude.rs      ← the runtime helpers generated programs may include
├── examples\           ← example .qw programs
├── tests\              ← test programs + their expected answers
└── target\release\qw.exe   ← the qw command (built by `cargo build --release`)
```

## The easiest way to try: the playground

```
cd C:\Users\My Computer\Desktop\qw
qw play
```

A window opens with a big code box. Change the code, press **Run** (or Ctrl+Enter),
and the output appears right below. The **input** box underneath feeds `ask` —
type one answer per line before running. Mistakes show the friendly error with hints.
Works completely offline, only on your own PC. (In a terminal it is `qw run file.qw`.)

## How to run a .qw program

```
qw run file.qw
```

The Windows download includes **install.bat** — double-click it once and qw is really
installed on the machine (no admin rights needed):

- qw lives in `%LOCALAPPDATA%\Programs\qw` (its own home, not your Desktop)
- `qw` works in **any** terminal from any folder (it is on your PATH)
- `.qw` files open in Notepad on double-click, and **Run with qw** appears in the right-click menu
- a Start Menu shortcut **qw playground** opens the coding window

Before installing, you can also just double-click `play.bat` inside the zip — nothing
is installed, the playground simply opens.

To run from the source folder instead:

```
cd C:\Users\My Computer\Desktop\qw
target\release\qw.exe run examples\hello.qw
```

The 4 commands:

| command | what it does |
|---|---|
| `qw run file.qw` | translate → compile → run it (compiled result is cached: same file runs instantly next time) |
| `qw check file.qw` | check for mistakes only (fast) |
| `qw show file.qw` | print the Rust that qw generates |
| `qw build file.qw` | translate + compile, keep the `.exe` next to your file |
| `qw play` | playground window: code box + Run button + output |
| `qw learn` | cheat sheet: how every qw word becomes Rust |

## How to edit a .qw file

Use any editor you like — qw is just a language, the editor is yours:

- **VS Code** (free, recommended): open the `qw` folder. For colored syntax,
  go to `File → Preferences → Settings`, search "files.associations", and add
  the item `"*.qw": "python"` (qw's look is closest to Python). Keep a terminal
  open next to it and re-run `target\release\qw.exe run myprogram.qw` after edits.
- **Notepad**: right-click the `.qw` file → Open with → Notepad. Simple and fine.
- Any other IDE works too — a `.qw` file is plain text.

## The language (v0.1)

Every line is a statement. Indented lines belong to the line above.

```qw
# comments start with # or --
name = "World"            # text
age = 14                  # number
height = 1.75             # float
happy = yes               # flag (yes/no/true/false)

say "Hello, {name}!"      # text with {interpolation}
say age + 5               # math
say 10 // 3               # whole-number division: 3
say 10 / 4                # decimal division: 2.5
say 2 ** 10               # power: 1024

if age > 10
    say "teen"            # 4-space indent (any consistent width)
else if age is 10
    say "exactly ten"
else
    say "young"

while age < 20
    age = age + 1

for i in 1..5             # numbers: 1, 2, 3, 4
    say i * i
for x in [10, 20, 30]     # lists
    say x
for ch in "abc"           # text: one letter at a time
    say ch

ask answer "Question? "   # read a line from the keyboard (text)
n = number(answer)        # convert text -> number

def square(number x) -> number
    return x ** 2

def greet(text who) -> text
    return "hi {who}"

say square(7)
say greet("qw")

xs = [1, 2, 3]            # lists hold ONE kind of thing
xs[0] = 9                 # change a list item
say xs[0]                 # 1 (negative positions count from the end)
say xs                    # 9, 2, 3
say len(xs)
say sum(xs)
say pick(xs)              # random item
say rnd(1, 6)             # random number 1..6
say split("a-b", "-")
say join(["a","b"], "+")
say name.upper
say contains("hi there", "there")
say replace("hi sam", "sam", "kim")
say max([3, 9, 1])

xs = [1, 2, 3]
xs = add(xs, 4)           # grow a list (also: push)
say xs                    # 1, 2, 3, 4

todo = numbers()          # begin EMPTY but typed (numbers/texts/floats/flags)
todo = add(todo, 7)
say sort(todo)            # 7 ; sorts smallest-first
say reverse("abc")        # cba

# maps: text keys, one kind of value (like lists)
ages = {"sam": 12, "kim": 9}
say ages["sam"]           # 12
ages["joe"] = 40          # add or change an entry
say len(ages)
say keys(ages)            # joe, kim, sam (keys stay sorted alphabetically)
say values(ages)
for name in ages          # walks the keys
    say "{name} is {ages[name]}"

# files
save("apples", "list.txt")    # write a file (overwrites)
append("bananas", "list.txt") # add a line at the end
story = read("list.txt")      # whole file as text
for item in lines("list.txt") # each line, one by one
    say item
```

**Synonym spellings — all of these are the same to qw:**

| meaning | spellings |
|---|---|
| print | `say` `echo` `print` `show` |
| true / false | `yes` `true` / `no` `false` |
| equals | `is` `==` |
| not equals | `is not` `!=` |
| and / or | `and` `&&` `&` / `or` `\|\|` `\|` |
| multiply | `*` `times` |
| loop forever | `again` (leaves with `stop`) |
| break / continue | `stop` / `skip` |
| comment | `#` `--` |

## Error messages (qw is strict on purpose)

One check shows every mistake it can find (up to 8 at a time):

```
error[E001]: 'nmae' was never set
  --> t.qw:1
  |
1 | say nmae
  | ^^^^^^^^
  = hint: make it first with 'nmae = ...', or check the spelling
```

| E001 | a name was never set |
| E002 | unknown function, or wrong number of inputs |
| E003 | syntax (missing bracket, quote, etc.) |
| E004 | something disallowed inside a `{...}` text piece |
| E005 | type clash (number vs text vs flag vs list) |
| E006 | a text method that doesn't exist |
| E007 | indentation / block structure |
| E008 | function return type mismatch |

And if a program stops while it runs (not a check mistake — a run crash), qw turns
the raw Rust panic into the same friendly style, pointing at the real qw line:

```
error[E901]: asking for item 9, but the list has 3 items — they are numbered 0 to 2
  --> qw line 2
   2 | say xs[9]
   = hint: positions start at 0, so the last one is number-of-items minus 1 — len(xs) counts the items
```

| code | what stopped the program |
|---|---|
| E901 | an item doesn't exist: index into a list (empty, too short, or past the end) |
| E902 | a map has no such key (it tells you the keys it does have) |
| E903 | divided by zero |
| E904 | a whole number got too big / too small for its type — use decimals (2.5) |
| E905 | the program tried to read your typing but the input ended |
| E990 | anything else — that looks like a qw bug, please report it |

(Version 0.8.2: install.bat — real installation: program folder, PATH, .qw file
association, Start Menu playground shortcut; playground Open a .qw file… and
Save to file… — real files in, real files out. Version 0.8.1: friendly runtime errors — a crash stops with a clear qw error that
points at the real line: E901 bad index, E902 missing map key, E904 number too big;
`def main` is refused as reserved. Version 0.8.0: run cache — unchanged files rerun
instantly; maps and lists can be def parameters and returns (nummap, textmap…,
numbers, texts…); add/push, contains, replace, reverse, sort, min/max; typed empty
lists numbers()/texts(); program arguments arg(n)/nargs(); playground Save button +
autosave to playground-last.qw. Earlier: 0.6.0 maps + item assignment +
all-mistakes-at-once; 0.5.0 language + CLI only.)

## Test that nothing broke (one double-click)

Double-click **`test.bat`**. It runs every program in the `tests` folder and compares
the output against the answer stored in its `.expected` file:

```
pass: tests\data.qw
pass: tests\flow.qw
...
ALL 5 TESTS PASS — qw is healthy
```

If a test says FAIL, the program's output changed — copy what the window shows
and report it. That is the whole job of a tester: run, compare, report.

## Rebuilding qw itself (only if you change src\main.rs)

```
cd C:\Users\My Computer\Desktop\qw
cargo build --release
```
