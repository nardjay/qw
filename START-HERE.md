# START HERE — learn qw in 20 minutes

No experience needed. Open the playground first:

**Double-click `play.bat`** (in this folder). A window opens with a code box
and a **Run** button. Type the examples below in the box, press Run, and the
output appears underneath. Change things. Breaking it is safe.

---

## Lesson 1 — make the computer talk

```qw
say "hello!"
```

Output:
```
hello!
```

`say` shows something. Whatever is inside `" "` is text.

Try it: change the message. Add a second `say` line. Press Run again.

---

## Lesson 2 — boxes for values (variables)

```qw
name = "Sam"
age = 12
say name
say age
```

Output:
```
Sam
12
```

`name = "Sam"` puts `"Sam"` into a box called `name`.
Four kinds of values:

| kind   | looks like     | example        |
|--------|----------------|----------------|
| text   | in quotes      | `"hello"`      |
| number | whole numbers  | `12`           |
| float  | decimal number | `1.5`          |
| flag   | yes/no         | `true`, `false`|

You can glue values into text with `{ }`:

```qw
name = "Sam"
age = 12
say "{name} is {age} years old"
```

Output:
```
Sam is 12 years old
```

---

## Lesson 3 — math

```qw
say 2 + 3        # 5
say 10 - 4       # 6
say 6 * 7        # 42
say 10 / 4       # 2.5   (keeps decimals)
say 10 // 3      # 3     (whole number divide)
say 2 ** 10      # 1024  (power)
say (2 + 3) * 4  # 20
```

Compare things — the answer is a flag (`true`/`false`):

```qw
say 5 > 3        # true
say 5 is 5       # true    (is means "equal")
say 5 is not 3   # true
say 5 > 3 and 2 > 1   # true
say 5 > 3 or 2 > 9    # true
say not (5 > 3)       # false
```

---

## Lesson 4 — ask (talk to the person)

```qw
ask name "what is your name? "
say "hi {name}!"
```

Run it, and in the **input box** type `Ada`, then press Run again.
Output:
```
what is your name? hi Ada!
```

`ask` always brings in **text**. Turn it into a number when you need one:

```qw
ask age "your age: "
age_n = number(age)
say "next year you will be {age_n + 1}"
```

Input: `12` → Output: `next year you will be 13`

---

## Lesson 5 — choices (if / else)

```qw
n = 7
if n > 5
    say "big"
else if n is 5
    say "five"
else
    say "small"
```

Output:
```
big
```

The indented lines (4 spaces) belong to the `if`. Only the matching branch runs.
Indentation is not decoration — it is the whole structure, like in Python.

---

## Lesson 6 — repeating (while / for / again)

```qw
n = 1
while n < 4
    say n
    n = n + 1
```

Output: `1` `2` `3` (each on its own line)

`for` repeats over something:

```qw
for i in 1..5       # the numbers 1,2,3,4
    say i * i

for ch in "abc"     # one letter at a time
    say ch

for x in [10, 20]   # one list item at a time
    say x
```

`again` loops forever until you `stop` (break) or `skip` (jump to next round):

```qw
n = 0
again
    n = n + 1
    if n is 3
        skip            # jump over 3
    if n > 5
        stop            # end the loop
    say n
say "done"
```

Output: `1` `2` `4` `5` `done`

---

## Lesson 7 — lists

A list holds many values of ONE kind:

```qw
colors = ["red", "green", "blue"]
say colors[0]        # red      (counting starts at 0)
say colors[2]        # blue
say colors[-1]       # blue     (negative counts from the end)
say len(colors)      # 3
colors[1] = "pink"   # replace an item
say colors
say pick(colors)     # one random item
```

Watch a list change as it runs:

```qw
xs = [1, 2, 3]
xs[0] = 99           # replace by position
say xs               # 99, 2, 3
```

---

## Lesson 8 — maps (look things up by name)

```qw
ages = {"sam": 12, "kim": 9}
say ages["sam"]       # 12
ages["joe"] = 40      # add a new entry
ages["sam"] = 13      # change one
say len(ages)         # 3
say keys(ages)        # joe, kim, sam
say values(ages)      # 40, 13, 9
for name in ages      # walks the keys
    say "{name} is {ages[name]}"
```

---

## Lesson 9 — your own commands (def)

```qw
def square(number x) -> number
    return x ** 2

def greet(text who) -> text
    return "hi {who}!"

say square(7)         # 49
say greet("qw")       # hi qw!
```

`def` teaches qw a new word. You write what types go in
(`number x`) and what type comes out (`-> number`). Inside, `return` sends
the answer back. qw checks that you keep that promise.

Lists and maps can go in and out too — use the plural/map type words:

```qw
def score(numbers xs) -> number     # a list of numbers goes in
    return max(xs)

def bump(numbers xs) -> numbers     # a list goes in, a list comes out
    xs = add(xs, 1)
    return xs

def greet(textmap m, text k) -> text    # a map of text values goes in
    return "hello " + m[k]

say score([7, 9, 4])       # 9
say bump([7, 9])           # 7, 8  (your list is untouched)

types you can use: number float text flag
                   numbers texts floats flags   (lists)
                   nummap textmap floatmap flagmap   (maps)
```

---

## Lesson 10 — files

```qw
save("apples", "basket.txt")     # write a file (overwrites it)
append("bananas", "basket.txt")  # add a line at the end
say read("basket.txt")           # whole file as one text
for item in lines("basket.txt")  # one line at a time
    say "got: {item}"
```

---

## All the words (quick reference)

| to...                    | write                          |
|--------------------------|--------------------------------|
| show something           | `say ...` (also echo/print/show) |
| put a value in a box     | `name = value`                 |
| ask the person           | `ask name "question: "`        |
| convert                  | `number(x)`, `float(x)`, `text(x)` |
| choose                   | `if ...` / `else if ...` / `else` |
| repeat while             | `while question`               |
| repeat over things       | `for x in 1..5` / list / text / map |
| loop forever             | `again` ... `stop` (break) ... `skip` (continue) |
| teach a new command      | `def name(type x) -> type`     |
| send an answer back      | `return value`                 |
| random number            | `rnd(1, 6)`                    |
| random list item         | `pick(xs)`                     |
| count                    | `len(x)`                       |
| grow a list              | `xs = add(xs, 4)` (also `push`) |
| begin an empty list      | `xs = numbers()` (also `texts()` `floats()` `flags()`) |
| is it in there?          | `contains("hi there", "hi")`, `contains(xs, 3)` |
| swap text pieces         | `replace(text, old, new)`      |
| biggest / smallest       | `max([3, 9, 1])` / `min(...)`  |
| sort / flip order        | `sort(xs)`, `reverse(xs)`, `reverse("abc")` |
| words you typed with it  | `arg(1)`, `arg(2)`, `nargs()`  |
| text tools               | `x.upper`, `x.lower`, `x.trim`, `x.len`, `x.chars` |
| text pieces              | `split("a-b", "-")`, `join(xs, "+")` |
| math tools               | `sum(xs)`, `round(x)`, `floor(x)`, `ceil(x)` |
| files                    | `save(t, f)`, `append(t, f)`, `read(f)`, `lines(f)` |
| comment (ignored line)   | `# like this` (also `--`)      |

Two spellings that mean the same (pick your favorite):
`say` = `echo` = `print` = `show` · `is` = `==` · `is not` = `!=` · `yes` = `true` · `no` = `false` · `and` = `&&` · `or` = `||`

---

## When something is wrong, qw tells you like this

```
error[E001]: 'nmae' was never set
  --> mycode.qw:3
  |
3 | say nmae
  | ^^^^^^^^
  = hint: make it first with 'nmae = ...', or check the spelling
```

The `^^^` points at the problem, and the hint says what to try.
Wrong kind of value? That is error E005. Full list in README.md.

---

## What next?

1. Change every example above until you are bored.
2. Make a guessing game (see `examples\guess.qw`).
3. Curious what Rust your code became? Run `qw show mycode.qw`.
4. When you want the full reference: `README.md` in this folder.
