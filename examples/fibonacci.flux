fn fib(n) = if n < 2 { n } else { fib(n - 1) + fib(n - 2) };

let i = 0;
while i < 10 {
    print fib(i);
    i = i + 1;
}
