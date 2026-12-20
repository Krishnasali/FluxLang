# FluxLang

[![Verify](https://github.com/Krishnasali/FluxLang/actions/workflows/verify.yml/badge.svg)](https://github.com/Krishnasali/FluxLang/actions/workflows/verify.yml)

A tiny language for writing integer programs and exploring how they become native code. The compiler is written in Rust with no external crates. You can inspect the LLVM instructions for any program before building it.

```text
fn double(x) = x * 2;
fn square(x) = x * x;

print 5 |> double |> square;
```

The pipeline passes 5 to `double`, then passes 10 to `square`. The program prints **100**.

## Get started

[Download the compiler](https://github.com/Krishnasali/FluxLang/releases/tag/v0.1.0) or build from source with stable Rust. To run or link programs, install Clang 17 or newer with the system C linker and runtime. On Windows use the x64 Visual Studio developer shell with LLVM and the C++ build tools. Set `FLUX_CLANG` if Clang is outside your PATH. Checking and emitting IR work without Clang.

```sh
git clone https://github.com/Krishnasali/FluxLang.git
cd FluxLang
cargo build --release
cargo test
cargo run -- run examples/fibonacci.flux
```

Use the executable in `target/release` or rename a downloaded binary to `flux` (Windows uses `flux.exe`). On Linux mark it executable with `chmod +x flux`. With the binary in your current folder, try these commands.

| Command | Result |
| --- | --- |
| `./flux check examples/report.flux` | Validate without running |
| `./flux ir examples/report.flux` | Print textual LLVM IR |
| `./flux run examples/report.flux` | Compile, run and print 553 |
| `./flux build examples/report.flux -o report` | Create a native executable at an unused path. Use `report.exe` on Windows. |

## Learn by example

- [Pipelines](examples/pipeline.flux) compose unary functions from left to right.
- [Fibonacci](examples/fibonacci.flux) combines recursion with a loop to print the first ten terms.
- [Sales report](examples/report.flux) totals five days of sales, applying a discount when a threshold is reached.
- [Control flow](tests/control.flux) demonstrates shadowing, forward calls and lazy branches.

## Language reference

Functions come first. A function takes zero or more comma-separated parameters and returns a single expression. Functions can call themselves and other functions, but cannot read top-level variables. Function and variable names occupy separate namespaces.

```text
fn abs(x) = if x < 0 { -x } else { x };
let n = -3;
while n < 1 {
    print n |> abs;
    n = n + 1;
}
```

- Use ASCII identifiers and decimal literals from 0 to 9223372036854775807. Start a line comment with `//`.
- Use `let` for a new binding and `=` to update an existing one. A loop body creates a new lexical scope and may shadow an outer variable.
- A zero condition is false. All other values are true. Comparisons yield 0 or 1. Both arms of an `if` are required and only the chosen expression runs.
- From tightest to loosest, operators are unary minus, `* / %`, `+ -`, `< <= > >=`, `== !=`, and `|>`. Binary operators associate to the left. Parentheses override precedence.
- All values are signed 64-bit integers. Addition, subtraction, negation and multiplication wrap. Division truncates toward zero. Division or remainder by zero and the minimum integer divided or reduced by −1 exit with status 2.
- End declarations, assignments, function definitions and print statements with a semicolon. A loop ends at its closing brace.

## Compiler design

```mermaid
flowchart LR
  A[Source] --> B[Lexer]
  B --> C[Precedence parser]
  C --> D[LLVM IR]
  D --> E[Clang]
  E --> F[Native program]
```

The [compiler](src/lib.rs) emits instructions during parsing. A stack of symbol tables resolves variables. A deferred check verifies function arity after all declarations are known. Loop allocations move into the entry block. Conditional expressions merge values through LLVM phi instructions using the actual exit blocks of each arm. The [CLI](src/main.rs) streams IR to Clang and cleans up temporary executables.

This first release supports integer programs only. There are no strings, arrays, external imports or input operations. Run trusted programs only. Native execution has no sandbox, recursion limit or time budget.

Maintained by [Krishna Sali](https://github.com/Krishnasali) · Created with AI assistance.
