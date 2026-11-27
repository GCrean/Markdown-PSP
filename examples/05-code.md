# Syntax Highlighting

```rust
use std::collections::HashMap;

fn main() {
    let mut m: HashMap<&str, i32> = HashMap::new();
    m.insert("answer", 42);
    println!("{:?}", m);
}
```

```python
def fib(n: int) -> int:
    return n if n < 2 else fib(n - 1) + fib(n - 2)

print([fib(i) for i in range(10)])
```

```javascript
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
(async () => { await sleep(10); console.log("done"); })();
```

```json
{ "name": "mdpsp", "version": "0.1.0", "ok": true }
```

```
plain block, no language
```

A block with HTML-special chars:

```html
<div class="a">&amp; 1 < 2</div>
```
