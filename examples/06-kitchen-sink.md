# Kitchen Sink

Everything together: **bold**, `code`, math $a^2 + b^2 = c^2$, and a table.

| Step | Formula |
|------|---------|
| 1 | $x^2$ |
| 2 | $\sqrt{x}$ |

$$
f(x) = \sum_{n=0}^{\infty} \frac{f^{(n)}(0)}{n!} x^n
$$

```mermaid
graph LR
    Source --> Parse --> Render --> HTML
    Render --> PNG
```

```rust
fn square(x: f64) -> f64 { x * x }
```

- [x] Unicode: héllo wörld, 日本語, emoji 🎉
- [ ] Edge cases: empty `` ` `` code, <b>inline html</b>

> Done.[^1]

[^1]: Footnote.
