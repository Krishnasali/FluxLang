use fluxlang::compile;
use std::process::Command;
fn output(file: &str) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_flux"))
        .args(["run", file])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n")
}
#[test]
fn pipeline() {
    assert_eq!(output("examples/pipeline.flux"), "100\n");
}
#[test]
fn recursion() {
    assert_eq!(
        output("examples/fibonacci.flux"),
        "0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n"
    );
}
#[test]
fn report() {
    assert_eq!(output("examples/report.flux"), "553\n");
}
#[test]
fn control() {
    assert_eq!(output("tests/control.flux"), "14\n8\n42\n-2\n1\n");
}
#[test]
fn guard() {
    let o = Command::new(env!("CARGO_BIN_EXE_flux"))
        .args(["run", "tests/error.flux"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}
macro_rules! rejects {
    ($name:ident,$src:expr,$msg:expr) => {
        #[test]
        fn $name() {
            let e = compile($src).unwrap_err();
            assert!(e.contains($msg), "{e}");
        }
    };
}
rejects!(arity, "fn f(x)=x; print f();", "expected 1");
rejects!(scope, "while 0 {let x=2;} print x;", "unknown variable");
rejects!(location, "// line\n  print @;", "2:9:");
rejects!(duplicate, "let n=1; let n=2;", "duplicate");
rejects!(missing, "print 5 |> unknown;", "unknown function");
rejects!(delimiter, "print (3+4;", "expected ')'");
rejects!(overflow, "print 999999999999999999999;", "out of range");
rejects!(params, "fn f(x,x)=x;", "duplicate binding");
rejects!(arm, "print if 1 { 2 };", "expected 'else'");
