# Mermaid Diagrams

## Flowchart

```mermaid
flowchart TD
    A[Markdown] --> B{Has Mermaid?}
    B -->|yes| C[Render SVG]
    B -->|no| D[Plain HTML]
    C --> E[Output]
    D --> E
```

## Sequence diagram

```mermaid
sequenceDiagram
    participant Editor
    participant Server as PSP Server
    Editor->>Server: preview/initialize
    Server-->>Editor: capabilities
    Editor->>Server: preview/render
    Server-->>Editor: png
```

## Class diagram

```mermaid
classDiagram
    class Session {
        +dispatch(msg)
        +render(params)
    }
    class Engine
    Session --> Engine : uses
```

## Pie chart

```mermaid
pie title Time spent
    "Parsing" : 15
    "Rendering" : 70
    "I/O" : 15
```
