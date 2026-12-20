//! FluxLang front end and textual LLVM backend.
use std::collections::HashMap;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    line: usize,
    col: usize,
}

impl Token<'_> {
    fn error(self, message: &str) -> String {
        format!(
            "{}:{}: {} (found '{}')",
            self.line, self.col, message, self.text
        )
    }
}

fn lex(src: &str) -> Result<Vec<Token<'_>>> {
    let mut out = Vec::new();
    let mut row = 1;
    for (i, line) in src.split('\n').enumerate() {
        row = i + 1;
        let mut s = line;
        while !s.is_empty() {
            let col = line.len() - s.len() + 1;
            let b = s.as_bytes()[0];
            if b.is_ascii_whitespace() {
                s = &s[1..];
                continue;
            }
            if s.starts_with("//") {
                break;
            }
            let len = if b.is_ascii_digit() {
                s.bytes().take_while(u8::is_ascii_digit).count()
            } else if b.is_ascii_alphabetic() || b == b'_' {
                s.bytes()
                    .take_while(|x| x.is_ascii_alphanumeric() || *x == b'_')
                    .count()
            } else if ["==", "!=", "<=", ">=", "|>"]
                .iter()
                .any(|op| s.starts_with(*op))
            {
                2
            } else if b"+-*/%<>=;,(){}".contains(&b) {
                1
            } else {
                return Err(format!(
                    "{row}:{col}: unexpected character '{}'",
                    s.chars().next().unwrap()
                ));
            };
            out.push(Token {
                text: &s[..len],
                line: row,
                col,
            });
            s = &s[len..];
        }
    }
    out.push(Token {
        text: "<end>",
        line: row,
        col: src.rsplit('\n').next().unwrap().len() + 1,
    });
    Ok(out)
}

const PRELUDE: &str = r#"@fmt = private constant [6 x i8] c"%lld\0A\00"
declare i32 @printf(ptr, ...)
declare void @exit(i32) noreturn
declare i32 @puts(ptr)
@bad = private constant [21 x i8] c"invalid i64 division\00"
define internal void @guard(i64 %x, i64 %y) {
entry:
  %zero = icmp eq i64 %y, 0
  %min = icmp eq i64 %x, -9223372036854775808
  %neg = icmp eq i64 %y, -1
  %overflow = and i1 %min, %neg
  %invalid = or i1 %zero, %overflow
  br i1 %invalid, label %fail, label %ok
fail:
  call i32 @puts(ptr @bad)
  call void @exit(i32 2)
  unreachable
ok:
  ret void
}
"#;

struct Compiler<'a> {
    tokens: Vec<Token<'a>>,
    pos: usize,
    counter: usize,
    depth: usize,
    scopes: Vec<HashMap<&'a str, String>>,
    functions: HashMap<&'a str, usize>,
    calls: Vec<(Token<'a>, usize)>,
    ir: String,
    slots: String,
    block: String,
}
impl<'a> Compiler<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens[self.pos]
    }
    fn take(&mut self) -> Token<'a> {
        let t = self.peek();
        if t.text != "<end>" {
            self.pos += 1;
        }
        t
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek().text != s {
            return false;
        }
        self.take();
        true
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.peek().error(&format!("expected '{s}'")))
        }
    }
    fn name(&mut self) -> Result<Token<'a>> {
        let t = self.take();
        let b = t.text.as_bytes()[0];
        if !(b.is_ascii_alphabetic() || b == b'_')
            || matches!(t.text, "fn" | "let" | "print" | "while" | "if" | "else")
        {
            Err(t.error("expected identifier"))
        } else {
            Ok(t)
        }
    }
    fn fresh(&mut self) -> String {
        self.counter += 1;
        format!("v{}", self.counter)
    }
    fn emit(&mut self, line: String) {
        self.ir.push_str(&format!("  {line}\n"));
    }
    fn value(&mut self, op: String) -> String {
        let v = format!("%{}", self.fresh());
        self.emit(format!("{v} = {op}"));
        v
    }
    fn label(&mut self, id: &str) {
        self.block = id.into();
        self.ir.push_str(&format!("{id}:\n"));
    }
    fn lookup(&self, t: Token) -> Result<String> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(t.text))
            .cloned()
            .ok_or_else(|| t.error("unknown variable"))
    }
    fn bind(&mut self, t: Token<'a>, v: String) -> Result<()> {
        let slot = format!("%{}", self.fresh());
        if self
            .scopes
            .last_mut()
            .unwrap()
            .insert(t.text, slot.clone())
            .is_some()
        {
            return Err(t.error("duplicate binding"));
        }
        // Hoist allocations so repeated loop iterations use constant stack space.
        self.slots.push_str(&format!("  {slot} = alloca i64\n"));
        self.emit(format!("store i64 {v}, ptr {slot}"));
        Ok(())
    }
    fn call(&mut self, name: Token<'a>, args: Vec<String>) -> String {
        self.calls.push((name, args.len()));
        let list = args
            .iter()
            .map(|a| format!("i64 {a}"))
            .collect::<Vec<_>>()
            .join(", ");
        self.value(format!("call i64 @flux_{}({list})", name.text))
    }
    fn condition(&mut self) -> Result<String> {
        let x = self.expr(0)?;
        Ok(self.value(format!("icmp ne i64 {x}, 0")))
    }
    // A conditional evaluates only its selected arm. Nested arms can change
    // the current block, so capture the actual predecessors for the phi.
    fn choose(&mut self) -> Result<String> {
        let c = self.condition()?;
        let (yes, no, end) = (self.fresh(), self.fresh(), self.fresh());
        self.emit(format!("br i1 {c}, label %{yes}, label %{no}"));
        self.label(&yes);
        self.expect("{")?;
        let x = self.expr(0)?;
        self.expect("}")?;
        let l = self.block.clone();
        self.emit(format!("br label %{end}"));
        self.expect("else")?;
        self.expect("{")?;
        self.label(&no);
        let y = self.expr(0)?;
        self.expect("}")?;
        let r = self.block.clone();
        self.emit(format!("br label %{end}"));
        self.label(&end);
        Ok(self.value(format!("phi i64 [ {x}, %{l} ], [ {y}, %{r} ]")))
    }
    fn atom(&mut self) -> Result<String> {
        if self.eat("if") {
            return self.choose();
        }
        if self.eat("-") {
            let x = self.expr(6)?;
            return Ok(self.value(format!("sub i64 0, {x}")));
        }
        if self.eat("(") {
            let x = self.expr(0)?;
            self.expect(")")?;
            return Ok(x);
        }
        if self.peek().text.as_bytes()[0].is_ascii_digit() {
            let n = self.take();
            return n
                .text
                .parse::<i64>()
                .map(|v| v.to_string())
                .map_err(|_| n.error("integer out of range"));
        }
        let t = self.name()?;
        if self.eat("(") {
            let mut args = vec![];
            if !self.eat(")") {
                loop {
                    args.push(self.expr(0)?);
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                }
            }
            Ok(self.call(t, args))
        } else {
            let slot = self.lookup(t)?;
            Ok(self.value(format!("load i64, ptr {slot}")))
        }
    }
    fn expr(&mut self, min: u8) -> Result<String> {
        if self.depth >= 96 {
            return Err(self.peek().error("expression nesting limit"));
        }
        self.depth += 1;
        let mut x = self.atom()?;
        loop {
            let (power, op) = match self.peek().text {
                "|>" => (1, "pipe"),
                "==" => (2, "eq"),
                "!=" => (2, "ne"),
                "<" => (3, "slt"),
                ">" => (3, "sgt"),
                "<=" => (3, "sle"),
                ">=" => (3, "sge"),
                "+" => (4, "add"),
                "-" => (4, "sub"),
                "*" => (5, "mul"),
                "/" => (5, "sdiv"),
                "%" => (5, "srem"),
                _ => break,
            };
            if power < min {
                break;
            }
            self.take();
            if op == "pipe" {
                let f = self.name()?;
                x = self.call(f, vec![x]);
                continue;
            }
            let y = self.expr(power + 1)?;
            if power <= 3 {
                let bit = self.value(format!("icmp {op} i64 {x}, {y}"));
                x = self.value(format!("zext i1 {bit} to i64"));
            } else {
                if op == "sdiv" || op == "srem" {
                    self.emit(format!("call void @guard(i64 {x}, i64 {y})"));
                }
                x = self.value(format!("{op} i64 {x}, {y}"));
            }
        }
        self.depth -= 1;
        Ok(x)
    }
    fn statement(&mut self) -> Result<()> {
        if self.eat("while") {
            if self.scopes.len() > 64 {
                return Err(self.peek().error("loop nesting limit"));
            }
            let (test, body, end) = (self.fresh(), self.fresh(), self.fresh());
            self.emit(format!("br label %{test}"));
            self.label(&test);
            let c = self.condition()?;
            self.expect("{")?;
            self.emit(format!("br i1 {c}, label %{body}, label %{end}"));
            self.label(&body);
            self.scopes.push(HashMap::new());
            while !self.eat("}") {
                self.statement()?;
            }
            self.scopes.pop();
            self.emit(format!("br label %{test}"));
            self.label(&end);
            return Ok(());
        }
        if self.eat("print") {
            let v = self.expr(0)?;
            self.emit(format!("call i32 (ptr, ...) @printf(ptr @fmt, i64 {v})"));
        } else {
            let declare = self.eat("let");
            let t = self.name()?;
            self.expect("=")?;
            let x = self.expr(0)?;
            if declare {
                self.bind(t, x)?;
            } else {
                let slot = self.lookup(t)?;
                self.emit(format!("store i64 {x}, ptr {slot}"));
            }
        }
        self.expect(";")
    }
    fn begin(&mut self) {
        self.scopes = vec![HashMap::new()];
        self.slots.clear();
        self.ir.clear();
        self.block = "entry".into();
    }
    fn module(mut self) -> Result<String> {
        let mut out = PRELUDE.to_string();
        while self.eat("fn") {
            self.begin();
            let f = self.name()?;
            self.expect("(")?;
            let mut params = vec![];
            if !self.eat(")") {
                loop {
                    let p = self.name()?;
                    let v = format!("%arg{}", params.len());
                    params.push(format!("i64 {v}"));
                    self.bind(p, v)?;
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                }
            }
            if self.functions.insert(f.text, params.len()).is_some() {
                return Err(f.error("duplicate function"));
            }
            self.expect("=")?;
            let result = self.expr(0)?;
            self.expect(";")?;
            out.push_str(&format!(
                "define i64 @flux_{}({}) {{\nentry:\n{}{}  ret i64 {result}\n}}\n",
                f.text,
                params.join(", "),
                self.slots,
                self.ir
            ));
        }
        self.begin();
        while self.peek().text != "<end>" {
            self.statement()?;
        }
        for (f, n) in self.calls {
            let count = self
                .functions
                .get(f.text)
                .ok_or_else(|| f.error("unknown function"))?;
            if n != *count {
                return Err(f.error(&format!("expected {count} arguments, got {n}")));
            }
        }
        out.push_str(&format!(
            "define i32 @main() {{\nentry:\n{}{}  ret i32 0\n}}\n",
            self.slots, self.ir
        ));
        Ok(out)
    }
}

/// Check a complete source file and return LLVM IR, or a position-aware diagnostic.
pub fn compile(source: &str) -> Result<String> {
    Compiler {
        tokens: lex(source)?,
        pos: 0,
        counter: 0,
        depth: 0,
        scopes: vec![],
        functions: HashMap::new(),
        calls: vec![],
        ir: String::new(),
        slots: String::new(),
        block: String::new(),
    }
    .module()
}
