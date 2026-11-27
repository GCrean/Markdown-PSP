# FULL Markdown Feature Showcase

A comprehensive sample exercising common Markdown, GFM, Math (KaTeX), and Mermaid features used by this project.

- Quick navigation:
  - [Headings](#headings)
  - [Inline styles](#inline-styles)
  - [Links and images](#links-and-images)
  - [Lists](#lists)
  - [Tables](#tables)
  - [Code blocks](#code-blocks)
  - [Blockquotes](#blockquotes)
  - [Rules and breaks](#rules-and-breaks)
  - [Footnotes](#footnotes)
  - [Math (KaTeX)](#math-katex)
  - [Diagrams (Mermaid)](#diagrams-mermaid)
  - [HTML in Markdown](#html-in-markdown)
  - [GFM extras](#gfm-extras)
  - [Escaping](#escaping)
  - [Appendix: Mixed content](#appendix-mixed-content)

> Tip: This single file combines and expands on all examples in the examples folder.

---

## Headings

# H1 Heading
## H2 Heading
### H3 Heading
#### H4 Heading
##### H5 Heading
###### H6 Heading

Paragraph under headings. Line breaks end with two spaces.  
This line is a soft-wrapped continuation.

## Inline styles

- Emphasis: *italic*, _italic_
- Strong: **bold**, __bold__
- Combined: ***bold italic***, ~~strikethrough~~
- Inline code: `let x = a * b + c;`
- Inline HTML: <kbd>Ctrl</kbd> + <kbd>C</kbd>
- Emoji: 🎉 ✅ 🤖
- Superscript/Subscript: H<sub>2</sub>O and x<sup>2</sup>
- Small caps via HTML: <span style="font-variant: small-caps;">Small Caps</span>

Edge cases:
- Escaped backticks: `` ` `` inside text
- Asterisks: \*not italic\*
- Underscores: this_is_not_emphasis

## Links and images

- Inline link: [Project README](https://github.com)
- Reference link: [KaTeX docs][katex], [Mermaid docs][mermaid]
- Autolink: https://example.com and email me at <test@example.com>
- Image (external):
  ![Mountains at dawn](https://upload.wikimedia.org/wikipedia/commons/thumb/4/4d/Matterhorn_Riffelsee_2012.jpg/640px-Matterhorn_Riffelsee_2012.jpg "A scenic photo")
- Image with reference: ![Mermaid Logo][mermaid-logo]

[katex]: https://katex.org/
[mermaid]: https://mermaid.js.org/
[mermaid-logo]: https://raw.githubusercontent.com/mermaid-js/mermaid/develop/img/header.png

## Lists

Unordered:

- Item A
  - Nested A.1
    - Nested A.1.a
- Item B

Ordered:

1. First
2. Second
   1. Second.1
   2. Second.2
3. Third

Task list (GFM):

- [x] Implement basic features
- [x] Add KaTeX and Mermaid
- [ ] Polish styles
  - [x] Dark mode
  - [ ] Print-friendly

## Tables

Simple:

| Feature     | Supported | Notes                  |
|-------------|-----------|------------------------|
| Bold        | Yes       | Use `**bold**`         |
| KaTeX       | Yes       | Inline and block math  |
| Mermaid     | Yes       | Graphs, sequence, etc. |

Alignment and mixed content:

| Left align | Center | Right | Code          | Math        |
|:-----------|:------:|------:|---------------|-------------|
| text       | mid    |   123 | `let x = 42;` | $x^2+y^2=z$ |
| more text  | ✓      |  4.20 | `println!();` | $\int_0^1$  |

Multi-line cells (GFM allows line breaks inside HTML <br> or soft-wrap):
| Step | Description                |
|------|----------------------------|
| 1    | Parse <br> Tokens          |
| 2    | Render <br> HTML and PNG   |

## Code blocks

Fenced code with language hints:

```rust
// Rust example
fn fibonacci(n: u32) -> u32 {
    match n {
        0 => 0,
        1 => 1,
        _ => fibonacci(n - 1) + fibonacci(n - 2),
    }
}
```

```python
def greet(name: str) -> str:
    return f"Hello, {name}!"
```

```javascript
// JS example
const nums = [1, 2, 3];
const squared = nums.map(n => n * n);
console.log(squared);
```

```bash
# Bash example
set -euo pipefail
echo "Building project..."
cargo build --release
```

```json
{
  "name": "example",
  "version": "1.0.0",
  "private": true
}
```

```diff
diff --git a/file.txt b/file.txt
- old line
+ new line
```

Code fence inside code fence (use longer fences):

````text
To show triple backticks literally:

```md
Here is a fenced block
with ``` backticks ``` inside.
```
````

Inline code in a paragraph: `a <= b && c != d`

## Blockquotes

> Simplicity is prerequisite for reliability.
> — Edsger Dijkstra
>
> - Quotes can include lists
> - And even code:
>
> ```text
> $ fortune | cowsay
> ```

Nested:

> Level 1
>> Level 2
>>> Level 3

## Rules and breaks

Horizontal rules:

---
***
___

Hard line break (two spaces at end)  
This is the next line.

## Footnotes

Footnotes add context.[^context] Multiple notes too.[^another]

[^context]: This is the primary footnote with more detail.
[^another]: Another footnote for demonstration.

## Math (KaTeX)

Inline math: $E = mc^2$, $\alpha + \beta = \gamma$, and $\lim_{x\to 0} \frac{\sin x}{x} = 1$.

Block math:

$$
\int_a^b f(x)\,dx = F(b) - F(a)
$$

Aligned equations:

$$
\begin{aligned}
f(x) &= x^3 - 3x \\
f'(x) &= 3x^2 - 3 \\
\text{Roots: } &\quad x = \{-1, 0, 1\}
\end{aligned}
$$

Matrix and vectors:

$$
A = \begin{bmatrix}
1 & 2 \\
3 & 4
\end{bmatrix},\quad
\vec v = \begin{pmatrix} 1 \\ 0 \end{pmatrix}
$$

Series:

$$
e^x = \sum_{n=0}^{\infty} \frac{x^n}{n!}
$$

## Diagrams (Mermaid)

Flowchart:

```mermaid
graph LR
  A[Start] --> B{Valid?}
  B -- Yes --> C[Process]
  B -- No  --> D[Handle error]
  C --> E[Finish]
  D --> E
```

Sequence:

```mermaid
sequenceDiagram
  participant User
  participant App
  participant Renderer
  User->>App: Open Markdown
  App->>Renderer: Render (HTML, PNG)
  Renderer-->>App: Result
  App-->>User: Preview
```

Class diagram:

```mermaid
classDiagram
  class Parser {
    +tokens: Vec<Token>
    +parse() SyntaxTree
  }
  class Renderer {
    +render(tree: SyntaxTree) Html
  }
  Parser --> Renderer : produces input for
```

## HTML in Markdown

<details>
  <summary>Expandable details block</summary>
  <p>This block uses native HTML, which most Markdown renderers pass through.</p>
  <ul>
    <li><b>Bold</b> via HTML</li>
    <li><i>Italic</i> via HTML</li>
    <li><code>Inline code</code> via HTML</li>
  </ul>
</details>

Centered note using HTML:

<div align="center">
  <em>Centered content via HTML alignment.</em>
</div>

## GFM extras

- Strikethrough: ~~deprecated~~
- Task lists: see above
- Tables: see above
- Autolink literals: URLs and emails auto-linked
- Mention-style text: @user and #123 (plain text unless your renderer links them)

Definition list (GFM):

Term 1
: Definition for term 1

Term 2
: First paragraph of definition
: Second paragraph of definition

Admonition-style blockquotes (GitHub style):

> [!NOTE]
> This is a note.

> [!WARNING]
> This is a warning.

## Escaping

Reserved characters you may need to escape in Markdown:

- Backslash: \\
- Backticks: \`
- Asterisk: \*
- Underscore: \_
- Braces: \{ \}
- Brackets: \[ \]
- Parentheses: \( \)
- Hash: \#
- Plus: \+
- Minus: \-
- Dot: \.
- Exclamation: \!
- Pipe: \|

Inline HTML angle brackets: &lt;tag&gt; and &amp; entity.

## Appendix: Mixed content

Everything together: **bold**, `code`, math $a^2 + b^2 = c^2$, emoji 🎯, and a table.

| Step | Formula   |
|------|-----------|
| 1    | $x^2$     |
| 2    | $\sqrt{x}$|

```mermaid
graph TD
  Source[Markdown] -->|Parse| AST
  AST -->|Render| HTML
  AST -->|Render| PNG
```

```rust
fn square(x: f64) -> f64 { x * x }
```

- [x] Unicode: héllo wörld, 日本語, 한국어, русский, العربية, हिन्दी
- [ ] Edge cases: empty `` ` `` code, <b>inline html</b>

> Done.[^done]

[^done]: Final footnote to close the showcase.